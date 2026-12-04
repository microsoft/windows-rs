# RDL tests

Run the portable parser, diagnostics, roundtrip, and metadata tests with:

```powershell
cargo test -p test_rdl
```

## Native MIDL comparison

The native suite requires Windows, Visual Studio C++ tools, and a Windows SDK. Run it from a
developer shell with `cl.exe` and the SDK's versioned `bin\<version>\<architecture>\midlrt.exe` on
`PATH`:

```powershell
cargo test -p test_rdl --features native-midl --test native
```

The suite uses the include directory belonging to that MIDL compiler, not a pinned SDK version.
Missing tools or SDK headers fail the selected suite. The existing x64 Windows test job runs it;
the default tests do not require MIDL and remain usable on other platforms.

`build.rs` enumerates `native\<fixture>\api.idl` and `api.rdl` pairs. Both files describe the same
declarations. Add a directory to add a test; no registration list is needed. A directory
whose name starts with `invalid_` must be rejected by both compilers. Native rejection must be a
WinRT semantic diagnostic, not a preprocessor or tool-discovery failure.
Fixtures named `midl3_*` use the bundled `Windows.winmd` through MIDL's `/reference` option and
contain MIDL 3 declarations without SDK IDL imports. Other fixtures use classic IDL imports.

Successful pairs compare runtime classes, interfaces, delegates, structs, and enums: type flags, base
types, implemented interfaces, methods, signatures, parameter flags and attributes, property/event
flags and semantics, custom attributes, and `MethodImpl` body/declaration identities. Fields retain
their names, types, flags, offsets, attributes, and typed constant values, including enum backing
fields. Class layout retains packing and size. Classic fixtures use matching explicit interface and
delegate IIDs; MIDL 3 fixtures exercise automatic generation except where native source context is
needed to reproduce an identity.

Field order and interface/delegate method order are preserved; type and class-method ordering is
ignored. Mapping bodies retain their full method descriptors, including attributes. Generic method
references retain their parameter positions. Return parameters compare their flags and attributes;
an absent unannotated return row and a named sequence-zero row carry the same return contract.
Non-return parameter names and sequences are retained. The comparison does not roundtrip through
RDL, whose writer omits class-member rows. Comparator regressions reject changed IIDs, reordered
interface slots, changed delegate signatures, and swapped or duplicated `MethodImpl` bodies. They
also detect reordered or changed struct fields, changed packing, and enum value or backing-type
changes.

Fixtures cover activation, composition, statics, closed generic interface collisions, split properties,
ambiguous methods/properties/events, overload families, and invalid factories and static names.
Overload fixtures include same-interface and cross-version families, zero/one/two defaults, partial
ambiguity, identical signatures, unannotated methods, and input/output arity including fill arrays.
Duplicate interface fixtures reject repeated ABI names in methods, overload attributes, and property
accessors, including properties of different types and collisions with ordinary methods. Portable
tests also preserve repeated Win32 names and architecture-specific declarations through roundtrips.
Record and enum duplicate fixtures require MIDL's duplicate-member diagnostic. Portable diagnostics
cover nested records, unions, bitfields, attribute declarations and arguments, parameters, generic
parameters, and namespace declarations. Positive cases preserve separate name scopes, enum aliases,
anonymous bitfield padding, generic arity, and disjoint architecture masks, including raw attributes.
Static overloads preserve their annotations. A bare original method can gain annotated overloads
in later versions of the same contract; same-version mixed declarations are rejected. The versioned
fixtures cover legacy and API-contract versions, shared and distinct ABI names, and inherited method
contract versions, including a default constructor introduced after its class.
The portable tests retain this overload coverage without requiring the SDK. Constructor pass arrays
are accepted; additional output parameters and fill arrays are rejected by both compilers.
This is not a general WinRT validator or an XAML/runtime test. Compiler output, both WinMD files,
and semantic snapshots remain under Cargo's `OUT_DIR\native\<fixture>` for diagnosis. `midlrt.txt`
includes the compiler exit code and its unfiltered standard output and standard error.

MIDL 3 fixtures cover default and parameterized constructors, instance and static methods and
properties, and an event, including synthesized default, factory, and static interfaces.
Constructor factory methods keep distinct names; static overloads carry `OverloadAttribute`.
Class-member mappings and attributes are compared along with the automatically generated IIDs.

Automatic IID fixtures cover primitive and named values, reference types, scalar outputs and returns,
all array directions, nested and multi-argument generic interfaces, generic delegates, runtime-class
arguments, nullable values, overload ABI names, and event accessors. Required generic interfaces and
their transitive requirements are listed explicitly in RDL. Native variants verify that adding,
reordering, or changing requirements does not change the IID.

Native regressions preserve two source-context limitations: renaming an otherwise identical file
changes the IID for a by-value `Guid` parameter, and SDK IDL definitions of `AsyncStatus` and
`EventRegistrationToken` hash differently from equivalent WinMD references. The by-value GUID
fixture uses an explicit IID; portable tests check that automatic generation rejects it. Event
removal uses MIDL's synthesized token spelling, distinct from an ordinary token parameter.
Portable tests retain the native IID values, explicit-accessor equivalence, and open-generic
identity behavior without requiring MIDL. This is signature coverage, not a general WinRT validator.

The inheritance fixture compares an unsealed base with a protected composable factory and a sealed
derived class with a public activation factory. It checks base-type identity, constructor access,
outer/inner parameters, and which members are declared on each class.

The MIDL 3 versioning fixture adds instance, constructor, and static members in a second API-contract
version. It compares generated interface names, the unchanged default interface, factory/static
availability, and contract attributes on projected members.

Property-version fixtures distinguish class, interface, and static availability. Instance properties
inherit the class's legacy version, with an interface fallback when the RDL class has no version.
Static properties use the `StaticAttribute` availability, and contract-based properties retain
`ContractVersionAttribute`.

Value-type fixtures cover nested struct fields, strings and GUIDs, signed enum limits and aliases,
and unsigned flags with combinations and high bits. These compare metadata, not native ABI layout
or calls.

Parameter fixtures cover scalar outputs and returns, pass/fill/receive arrays, and array returns on
interfaces and delegates. Mixed signatures check parameter sequencing after array counts collapse
into metadata array types. Counted fill arrays retain `LengthIsAttribute` references to either the
return value or an output parameter.

The portable `closed_generic_collisions` test preserves the reviewed `IVector<i32>` /
`IVector<String>` naming case. It does not assert complete native collection-class equivalence:
MIDL adds required `IIterable` implementations, while RDL requires them to be listed, and MIDL omits
the referenced `GetMany` parameter's `LengthIsAttribute` from its class method. RDL preserves that
attribute. The paired naming fixture uses `IIterable` and `IKeyValuePair` to isolate closed member
identities without discarding parameter annotations.

The constructor fixtures preserve the unannotated `WithName(String)` / `WithPass([i32])` failure.
Native MIDL rejects equal constructor arities with zero, one, or two `DefaultOverload` annotations,
including an activation factory pair sharing an `Overload` name. Annotated activation factories
with different constructor arities are valid; their overload annotations remain on the factory
methods, not the constructors. Composable factories reject overload annotations and also require
distinct constructor arities after removing their outer and inner parameters.
