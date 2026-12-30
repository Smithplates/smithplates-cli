$version: "2.0"

namespace smithplates.cli

/// Expose this operation at an explicit CLI path.
@trait(selector: "operation")
structure command {
    /// Command groups followed by the verb, e.g. ["items", "put"].
    @required
    path: CommandPath
}

@length(min: 1)
list CommandPath {
    member: CommandName
}

@pattern("^[a-z][a-z0-9]*(-[a-z0-9]+)*$")
string CommandName

/// A single-letter alias without the leading dash.
@pattern("^[A-Za-z]$")
string ShortName

/// Bind a positional argument. Use @option or @flag for named inputs.
@trait(selector: "structure > member", conflicts: [option, flag])
structure arg {
    /// One-based position within the command.
    @required
    @range(min: 1)
    position: Integer

    /// Encoding of one value, or of each element for repeated arguments.
    encoding: Encoding
}

/// Bind a named argument that requires an explicit value, even for Booleans.
@trait(selector: "structure > member", conflicts: [arg, flag])
structure option {
    /// Option name without --. Defaults to the member name in kebab case.
    long: CommandName

    short: ShortName

    /// Encoding of one value, or of each element for repeated options.
    encoding: Encoding
}

/// Bind a scalar Boolean as a named switch, e.g. --verbose.
@trait(selector: "structure > member :test(> boolean)", conflicts: [arg, option])
structure flag {
    /// Flag name without --. Defaults to the member name in kebab case.
    long: CommandName

    short: ShortName
}

enum Encoding {
    TEXT = "text"
    JSON = "json"
    BASE64 = "base64"
}
