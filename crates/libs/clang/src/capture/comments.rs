use super::*;

type Token = (CXTokenKind, String, CXSourceLocation, u32);

/// Top-level preprocessing entities ordered by source position.
///
/// `clang_getCursor` searches the whole translation unit for each location. Preprocessing
/// entity ranges are nested or disjoint, and file locations share one ordered address space, so
/// the innermost entity containing a token is found by a binary search and a walk up its parents.
pub(super) struct Expansions(Vec<Entity>);

struct Entity {
    begin: u32,
    end: u32,
    parent: Option<usize>,
    cursor: CXCursor,
}

impl Expansions {
    pub(super) fn new(declarations: &[CXCursor]) -> Self {
        let mut entities: Vec<_> = declarations
            .iter()
            .filter(|cursor| unsafe { clang_isPreprocessing(clang_getCursorKind(**cursor)) } != 0)
            .map(|cursor| {
                let extent = unsafe { clang_getCursorExtent(*cursor) };
                Entity {
                    begin: extent.begin_int_data,
                    end: extent.end_int_data,
                    parent: None,
                    cursor: *cursor,
                }
            })
            .collect();
        entities.sort_by_key(|entity| (entity.begin, std::cmp::Reverse(entity.end)));
        let mut open: Vec<usize> = Vec::new();
        for index in 0..entities.len() {
            while open
                .last()
                .is_some_and(|parent| entities[*parent].end <= entities[index].begin)
            {
                open.pop();
            }
            entities[index].parent = open.last().copied();
            open.push(index);
        }
        Self(entities)
    }

    /// The innermost macro expansion containing a token. `clang_getCursor` reports the same
    /// expansion unless its declaration pass stops first and reports an overlapping declaration.
    /// Tokens within other preprocessing entities, such as macro definitions, defer to
    /// `clang_getCursor`, which reports expansions written inside a definition.
    fn cursor(&self, unit: CXTranslationUnit, location: CXSourceLocation) -> CXCursor {
        const MACRO_LOCATION: u32 = 1 << 31;
        let at = location.int_data;
        if at & MACRO_LOCATION != 0 {
            return unsafe { clang_getCursor(unit, location) };
        }
        let mut index = self
            .0
            .partition_point(|entity| entity.begin <= at)
            .checked_sub(1);
        while let Some(current) = index {
            let entity = &self.0[current];
            if at < entity.end {
                return if entity.cursor.kind == CXCursor_MacroExpansion {
                    entity.cursor
                } else {
                    unsafe { clang_getCursor(unit, location) }
                };
            }
            index = entity.parent;
        }
        unsafe { clang_getNullCursor() }
    }
}

/// Tokens of `owner`'s extent, or `None` when the extent spans more than one expansion file.
fn tokens(owner: CXCursor) -> Result<Option<Vec<Token>>, Error> {
    let unit = unsafe { clang_Cursor_getTranslationUnit(owner) };
    let mut extent = unsafe { clang_getCursorExtent(owner) };
    let (source_file, _) = expansion(unsafe { clang_getRangeStart(extent) });
    let (end_file, _) = expansion(unsafe { clang_getRangeEnd(extent) });
    if source_file.is_null() || source_file != end_file {
        return Ok(None);
    }
    let status = unsafe { windows_clang_getExpansionRange(unit, extent, &raw mut extent) };
    check(status, owner, "source expansion range unavailable")?;
    let mut tokens = std::ptr::null_mut();
    let mut count = 0;
    unsafe {
        clang_tokenize(unit, extent, &raw mut tokens, &raw mut count);
    }
    let mut owned = Vec::new();
    let mut same_file = true;
    for index in 0..count as usize {
        let token = unsafe { *tokens.add(index) };
        let location = unsafe { clang_getTokenLocation(unit, token) };
        let (file, offset) = expansion(location);
        same_file &= file == source_file;
        let kind = unsafe { clang_getTokenKind(token) };
        owned.push((
            kind,
            if matches!(
                kind,
                CXToken_Punctuation | CXToken_Comment | CXToken_Identifier
            ) {
                text(unsafe { clang_getTokenSpelling(unit, token) })
            } else {
                String::new()
            },
            location,
            offset,
        ));
    }
    unsafe {
        clang_disposeTokens(unit, tokens, count);
    }
    Ok(same_file.then_some(owned))
}

impl Capture<'_> {
    pub(super) fn parameter_macros(&mut self, parameter: CXCursor) -> Result<(), Error> {
        let unit = unsafe { clang_Cursor_getTranslationUnit(parameter) };
        let location = unsafe { clang_getCursorLocation(parameter) };
        let (file, offset) = expansion(location);
        let mut spelling_file = std::ptr::null_mut();
        let mut spelling_offset = 0;
        unsafe {
            clang_getSpellingLocation(
                location,
                &raw mut spelling_file,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut spelling_offset,
            );
        }
        if (file, offset) == (spelling_file, spelling_offset) {
            return Ok(());
        }
        let cursor =
            unsafe { clang_getCursor(unit, clang_getLocationForOffset(unit, file, offset)) };
        if cursor.kind != CXCursor_MacroExpansion {
            return Err(unsupported(
                parameter,
                "parameter macro ownership is unavailable",
            ));
        }
        if macro_parameter_markers(&self.expansions, cursor)? {
            return Err(unsupported(
                parameter,
                "macro-generated parameter annotations are unsupported",
            ));
        }
        Ok(())
    }

    /// Comments between the start of a method declaration and its name.
    pub(super) fn method_comments(&mut self, method: CXCursor) -> Result<Vec<Comment>, Error> {
        let Some(owned) = tokens(method)? else {
            return Ok(Vec::new());
        };
        let name = expansion(unsafe { clang_getCursorLocation(method) }).1;
        Ok(owned
            .iter()
            .take_while(|(_, _, _, offset)| *offset < name)
            .filter(|(kind, ..)| *kind == CXToken_Comment)
            .map(|(_, text, location, _)| Comment {
                text: text.clone(),
                location: self.location_at(*location),
            })
            .collect())
    }

    pub(super) fn parameter_contracts(
        &mut self,
        owner: CXCursor,
        parameters: &mut [Parameter],
    ) -> Result<(), Error> {
        if parameters.is_empty() {
            return Ok(());
        }
        let Some(owned) = tokens(owner)? else {
            return Ok(());
        };
        let cursors: Vec<_> = children(owner)
            .into_iter()
            .filter(|cursor| cursor.kind == CXCursor_ParmDecl)
            .collect();
        if cursors.len() != parameters.len() {
            return unresolved_parameter_contracts(&self.expansions, owner, &owned);
        }
        let spans: Vec<_> = cursors
            .iter()
            .map(|cursor| unsafe {
                let range = clang_getCursorExtent(*cursor);
                let start = self.location_at(clang_getRangeStart(range));
                let end = self.location_at(clang_getRangeEnd(range));
                (start, end)
            })
            .collect();
        let file = spans[0].0.file;
        if spans
            .iter()
            .any(|(start, end)| start.file != file || end.file != file)
            || spans
                .windows(2)
                .any(|pair| pair[0].1.offset >= pair[1].0.offset)
        {
            return unresolved_parameter_contracts(&self.expansions, owner, &owned);
        }
        let source_file =
            expansion(unsafe { clang_getRangeStart(clang_getCursorExtent(cursors[0])) }).0;
        if expansion(unsafe { clang_getRangeStart(clang_getCursorExtent(owner)) }).0 != source_file
        {
            return unresolved_parameter_contracts(&self.expansions, owner, &owned);
        }
        // Select the innermost parentheses enclosing every compiler-owned parameter span.
        let mut stack = Vec::new();
        let mut ends = vec![None; owned.len()];
        let mut open = None;
        for (index, (kind, text, _, offset)) in owned.iter().enumerate() {
            if *kind != CXToken_Punctuation {
                continue;
            }
            if matches!(text.as_str(), "(" | "[" | "{") {
                stack.push(index);
            } else if matches!(text.as_str(), ")" | "]" | "}")
                && let Some(start) = stack.pop()
            {
                ends[start] = Some(index);
                if text == ")"
                    && open.is_none()
                    && owned[start].3 < spans[0].0.offset
                    && spans.last().unwrap().1.offset <= *offset
                {
                    open = Some((start, index));
                }
            }
        }
        let Some((open, close)) = open else {
            return unresolved_parameter_contracts(&self.expansions, owner, &owned);
        };
        let mut separators = Vec::new();
        let mut token = open + 1;
        while token < close {
            if let Some(end) = ends[token] {
                token = end + 1;
            } else {
                if owned[token].0 == CXToken_Punctuation && owned[token].1 == "," {
                    separators.push(token);
                }
                token += 1;
            }
        }
        let mut boundaries = vec![open];
        for pair in spans.windows(2) {
            let mut commas = separators.iter().copied().filter(|index| {
                let offset = owned[*index].3;
                offset >= pair[0].1.offset && offset < pair[1].0.offset
            });
            let Some(boundary) = commas.next() else {
                return unresolved_parameter_contracts(&self.expansions, owner, &owned);
            };
            if commas.next().is_some() {
                return unresolved_parameter_contracts(&self.expansions, owner, &owned);
            }
            boundaries.push(boundary);
        }
        boundaries.push(close);
        let unit = unsafe { clang_Cursor_getTranslationUnit(owner) };
        for (index, parameter) in parameters.iter_mut().enumerate() {
            let mut skip = 0;
            for token in boundaries[index] + 1..boundaries[index + 1] {
                if token <= skip {
                    continue;
                }
                let (kind, text, location, offset) = &owned[token];
                if parameter.default.as_ref().is_some_and(|value| {
                    value.location.file == file && *offset >= value.location.offset
                }) {
                    break;
                }
                if *kind == CXToken_Comment && *offset < spans[index].0.offset {
                    parameter.comments.push(Comment {
                        text: text.clone(),
                        location: self.location_at(*location),
                    });
                }
                // Only the current declarator owns these markers, not nested callback
                // parameters, annotation arguments, array bounds, or default expressions.
                if *kind == CXToken_Punctuation {
                    if text == "=" && parameter.default.is_some() {
                        break;
                    }
                    if let Some(end) = ends[token] {
                        let mut declarator = 0;
                        if text == "(" {
                            let status = unsafe {
                                windows_clang_isParameterDeclaratorParen(
                                    cursors[index],
                                    *location,
                                    &raw mut declarator,
                                )
                            };
                            check(status, cursors[index], "parameter declarator query failed")?;
                        }
                        if declarator == 0 {
                            skip = end;
                        }
                    }
                }
                if *kind == CXToken_Identifier {
                    let cursor = self.expansions.cursor(unit, *location);
                    if cursor.kind != CXCursor_MacroExpansion {
                        continue;
                    }
                    if let Some(marker) = parameter_marker(cursor)? {
                        parameter.attributes.push(Attribute {
                            kind: AttributeKind::ParameterMarker(marker),
                            location: Some(self.location_at(*location)),
                        });
                    } else if macro_parameter_markers(&self.expansions, cursor)? {
                        return Err(unsupported(
                            cursors[index],
                            "macro-generated parameter annotations are unsupported",
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

fn unresolved_parameter_contracts(
    expansions: &Expansions,
    owner: CXCursor,
    owned: &[Token],
) -> Result<(), Error> {
    let unit = unsafe { clang_Cursor_getTranslationUnit(owner) };
    for (kind, _, location, _) in owned {
        if *kind == CXToken_Identifier {
            let cursor = expansions.cursor(unit, *location);
            if cursor.kind == CXCursor_MacroExpansion
                && macro_parameter_markers(expansions, cursor)?
            {
                return Err(unsupported(
                    owner,
                    "parameter annotation ownership is unavailable",
                ));
            }
        }
    }
    Ok(())
}

fn macro_parameter_markers(expansions: &Expansions, cursor: CXCursor) -> Result<bool, Error> {
    let has_markers = |cursor| {
        let mut markers = 0;
        let status = unsafe { windows_clang_macroHasParameterMarkers(cursor, &raw mut markers) };
        if status == WindowsClangIndeterminate {
            return Err(unsupported(
                cursor,
                "token-pasted parameter annotations are unsupported",
            ));
        }
        check(status, cursor, "parameter macro query failed")?;
        Ok::<_, Error>(markers != 0)
    };
    if has_markers(cursor)? {
        return Ok(true);
    }
    let unit = unsafe { clang_Cursor_getTranslationUnit(cursor) };
    let source = tokens(cursor)?
        .ok_or_else(|| unsupported(cursor, "parameter macro source is unavailable"))?;
    for (kind, _, location, _) in source {
        if kind == CXToken_Identifier {
            let argument = expansions.cursor(unit, location);
            if argument.kind == CXCursor_MacroExpansion
                && Cursor(argument) != Cursor(cursor)
                && has_markers(argument)?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn parameter_marker(expansion: CXCursor) -> Result<Option<ParameterMarker>, Error> {
    let definition = unsafe { clang_getCursorReferenced(expansion) };
    if definition.kind != CXCursor_MacroDefinition {
        return Ok(None);
    }
    let Some(tokens) = tokens(definition)? else {
        return Ok(None);
    };
    if tokens
        .iter()
        .filter(|(kind, ..)| *kind != CXToken_Comment)
        .count()
        != 1
    {
        return Ok(None);
    }
    let name = text(unsafe { clang_getCursorSpelling(expansion) });
    Ok(match name.as_str() {
        "IN" => Some(ParameterMarker::Input),
        "OUT" => Some(ParameterMarker::Output),
        "OPTIONAL" => Some(ParameterMarker::Optional),
        _ => None,
    })
}
