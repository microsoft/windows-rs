use super::*;

const SECTION_ALIGNMENT: u32 = 4096;
const FILE_ALIGNMENT: u32 = 512;

#[repr(C)]
#[derive(Default)]
struct METADATA_HEADER {
    signature: u32,
    major_version: u16,
    minor_version: u16,
    reserved: u32,
    length: u32,
    version: [u8; 20],
    flags: u16,
    streams: u16,
}

const METADATA_SIGNATURE: u32 = 0x424A_5342;

#[repr(C)]
struct STREAM_HEADER<const LEN: usize> {
    offset: u32,
    size: u32,
    name: [u8; LEN],
}

impl<const LEN: usize> STREAM_HEADER<LEN> {
    fn new(offset: u32, size: u32, name: &[u8; LEN]) -> Self {
        Self {
            offset: offset.to_le(),
            size: size.to_le(),
            name: *name,
        }
    }
    fn next_offset(&self) -> u32 {
        u32::from_le(self.offset) + u32::from_le(self.size)
    }
}

impl File {
    pub fn into_stream(mut self) -> Vec<u8> {
        self.records.Constant.extend(self.Constant.values());

        let type_names: HashMap<_, _> = self
            .TypeRef
            .iter()
            .flat_map(|(namespace, types)| {
                types.iter().map(move |(name, id)| (*id, (namespace, name)))
            })
            .collect();
        let constructors: Vec<_> = self
            .records
            .MemberRef
            .iter()
            .zip(&self.member_ref_signatures)
            .map(|(member, signature)| {
                let parent = match member.Parent {
                    MemberRefParent::TypeRef(parent) => Some(type_names[&parent]),
                    MemberRefParent::TypeSpec(_) => None,
                };
                (parent, self.strings.get(member.Name), signature)
            })
            .collect();

        // Rank constructors by content so attributes can be compared by rank.
        let mut order: Vec<_> = (0..constructors.len()).collect();
        order.sort_by_key(|index| constructors[*index]);
        let mut ranks = vec![0; constructors.len()];
        for pair in order.windows(2) {
            let [previous, next] = *pair else {
                unreachable!()
            };
            ranks[next] =
                ranks[previous] + usize::from(constructors[previous] != constructors[next]);
        }

        // Row IDs and heap offsets depend on insertion order; compare their contents instead.
        let mut attributes = std::mem::take(&mut self.Attribute);
        attributes.sort_by(|left, right| {
            let AttributeType::MemberRef(left_ctor) = left.Type;
            let AttributeType::MemberRef(right_ctor) = right.Type;
            left.Parent
                .cmp(&right.Parent)
                .then_with(|| ranks[left_ctor.0 as usize].cmp(&ranks[right_ctor.0 as usize]))
                .then_with(|| self.blobs.get(left.Value).cmp(self.blobs.get(right.Value)))
        });
        self.records.Attribute.extend(attributes);

        self.records
            .GenericParam
            .extend(self.GenericParam.values().flatten());

        debug_assert!(
            self.records
                .ClassLayout
                .iter()
                .map(|r| r.Parent)
                .is_sorted()
        );

        debug_assert!(self.records.Constant.iter().map(|r| r.Parent).is_sorted());
        debug_assert!(self.records.Attribute.iter().map(|r| r.Parent).is_sorted());

        debug_assert!(
            self.records
                .GenericParam
                .iter()
                .map(|r| r.Owner)
                .is_sorted()
        );

        debug_assert!(
            self.records
                .ImplMap
                .iter()
                .map(|r| r.MemberForwarded)
                .is_sorted()
        );

        debug_assert!(
            self.records
                .NestedClass
                .iter()
                .map(|r| r.NestedClass)
                .is_sorted()
        );

        // Serialize the heaps and tables.

        let (mut strings, string_offsets) = self.strings.into_stream();
        let mut blobs = self.blobs.into_stream();
        let mut records = self.records.into_stream(&string_offsets);

        if [records.len(), strings.len(), blobs.len()]
            .iter()
            .any(|len| *len > u32::MAX as usize)
        {
            panic!("heap too large");
        }

        let mut guids = vec![0u8; 16]; // zero guid
        let size_of_streams = records.len() + guids.len() + strings.len() + blobs.len();

        let dos = IMAGE_DOS_HEADER {
            e_magic: (IMAGE_DOS_SIGNATURE as u16).to_le(),
            e_lfarlc: 64u16.to_le(),
            e_lfanew: (size_of::<IMAGE_DOS_HEADER>() as i32).to_le(),
            ..Default::default()
        };

        let file = IMAGE_FILE_HEADER {
            Machine: (IMAGE_FILE_MACHINE_I386 as u16).to_le(),
            NumberOfSections: 1u16.to_le(),
            SizeOfOptionalHeader: (size_of::<IMAGE_OPTIONAL_HEADER32>() as u16).to_le(),
            Characteristics: ((IMAGE_FILE_DLL
                | IMAGE_FILE_32BIT_MACHINE
                | IMAGE_FILE_EXECUTABLE_IMAGE) as u16)
                .to_le(),
            ..Default::default()
        };

        let mut optional = IMAGE_OPTIONAL_HEADER32 {
            Magic: (IMAGE_NT_OPTIONAL_HDR32_MAGIC as u16).to_le(),
            MajorLinkerVersion: 11,
            SizeOfInitializedData: 1024u32.to_le(),
            ImageBase: 0x400000u32.to_le(),
            SectionAlignment: SECTION_ALIGNMENT.to_le(),
            FileAlignment: FILE_ALIGNMENT.to_le(),
            MajorOperatingSystemVersion: 6u16.to_le(),
            MinorOperatingSystemVersion: 2u16.to_le(),
            MajorSubsystemVersion: 6u16.to_le(),
            MinorSubsystemVersion: 2u16.to_le(),
            SizeOfHeaders: FILE_ALIGNMENT.to_le(),
            Subsystem: (IMAGE_SUBSYSTEM_WINDOWS_CUI as u16).to_le(),
            DllCharacteristics: ((IMAGE_DLLCHARACTERISTICS_NX_COMPAT
                | IMAGE_DLLCHARACTERISTICS_NO_SEH
                | IMAGE_DLLCHARACTERISTICS_DYNAMIC_BASE) as u16)
                .to_le(),
            SizeOfStackReserve: 0x100000u32.to_le(),
            SizeOfHeapReserve: 4096u32.to_le(),
            LoaderFlags: 0x100000u32.to_le(),
            NumberOfRvaAndSizes: 16u32.to_le(),
            ..Default::default()
        };

        let mut section = IMAGE_SECTION_HEADER {
            Name: *b".text\0\0\0",
            Characteristics: 0x4000_0020u32.to_le(),
            VirtualAddress: SECTION_ALIGNMENT.to_le(),
            ..Default::default()
        };

        let mut clr = IMAGE_COR20_HEADER {
            cb: (size_of::<IMAGE_COR20_HEADER>() as u32).to_le(),
            MajorRuntimeVersion: 2u16.to_le(),
            MinorRuntimeVersion: 5u16.to_le(),
            Flags: 1u32.to_le(),
            ..Default::default()
        };

        let metadata = METADATA_HEADER {
            signature: METADATA_SIGNATURE.to_le(),
            major_version: 1u16.to_le(),
            minor_version: 1u16.to_le(),
            length: 20u32.to_le(),
            version: *b"WindowsRuntime 1.4\0\0",
            streams: 4u16.to_le(),
            ..Default::default()
        };

        type TablesHeader = STREAM_HEADER<4>;
        type StringsHeader = STREAM_HEADER<12>;
        type GuidsHeader = STREAM_HEADER<8>;
        type BlobsHeader = STREAM_HEADER<8>;

        let size_of_stream_headers = size_of::<TablesHeader>()
            + size_of::<StringsHeader>()
            + size_of::<GuidsHeader>()
            + size_of::<BlobsHeader>();

        let size_of_image = FILE_ALIGNMENT as usize
            + size_of::<IMAGE_COR20_HEADER>()
            + size_of::<METADATA_HEADER>()
            + size_of_stream_headers
            + size_of_streams;

        let virtual_size = size_of_image as u32 - FILE_ALIGNMENT;

        // Writing a union field is safe; the union variants (VirtualSize and PhysicalAddress)
        // are both u32, so any bit pattern is valid for either variant.
        section.Misc.VirtualSize = virtual_size.to_le();

        let raw_size = round(virtual_size as usize, FILE_ALIGNMENT as usize) as u32;
        section.SizeOfRawData = raw_size.to_le();

        optional.SizeOfImage = (round(
            SECTION_ALIGNMENT as usize + raw_size as usize,
            SECTION_ALIGNMENT as usize,
        ) as u32)
            .to_le();

        optional.DataDirectory[IMAGE_DIRECTORY_ENTRY_COM_DESCRIPTOR as usize] =
            IMAGE_DATA_DIRECTORY {
                VirtualAddress: SECTION_ALIGNMENT.to_le(),
                Size: (size_of::<IMAGE_COR20_HEADER>() as u32).to_le(),
            };

        section.PointerToRawData = FILE_ALIGNMENT.to_le();

        clr.MetaData.VirtualAddress =
            (SECTION_ALIGNMENT + size_of::<IMAGE_COR20_HEADER>() as u32).to_le();

        let metadata_size = virtual_size - size_of::<IMAGE_COR20_HEADER>() as u32;
        clr.MetaData.Size = metadata_size.to_le();

        let mut buffer = Vec::<u8>::new();
        buffer.write_header(&dos);
        buffer.write_u32(IMAGE_NT_SIGNATURE as u32);
        buffer.write_header(&file);
        buffer.write_header(&optional);
        buffer.write_header(&section);
        debug_assert!(buffer.len() < FILE_ALIGNMENT as usize);
        buffer.resize(FILE_ALIGNMENT as usize, 0);
        buffer.write_header(&clr);
        let metadata_offset = buffer.len();
        buffer.write_header(&metadata);

        let stream_offset = buffer.len() - metadata_offset + size_of_stream_headers;

        let tables_header =
            TablesHeader::new(stream_offset as u32, records.len() as u32, b"#~\0\0");

        let strings_header = StringsHeader::new(
            tables_header.next_offset(),
            strings.len() as u32,
            b"#Strings\0\0\0\0",
        );

        let guids_header = GuidsHeader::new(
            strings_header.next_offset(),
            guids.len() as u32,
            b"#GUID\0\0\0",
        );

        let blobs_header = BlobsHeader::new(
            guids_header.next_offset(),
            blobs.len() as u32,
            b"#Blob\0\0\0",
        );

        buffer.write_header(&tables_header);
        buffer.write_header(&strings_header);
        buffer.write_header(&guids_header);
        buffer.write_header(&blobs_header);

        buffer.append(&mut records);
        buffer.append(&mut strings);
        buffer.append(&mut guids);
        buffer.append(&mut blobs);

        let unpadded_size = buffer.len();
        buffer.resize(FILE_ALIGNMENT as usize + raw_size as usize, 0);

        assert_eq!(metadata_size as usize, unpadded_size - metadata_offset);
        assert_eq!(FILE_ALIGNMENT as usize + raw_size as usize, buffer.len());

        buffer
    }
}
