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

/// Bind a structure member when the structure is used as command input.
@trait(selector: "structure > member")
structure arg {
    /// One-based position. Cannot be combined with long or short.
    @range(min: 1)
    position: Integer

    /// Flag name without --. Defaults to the member name in kebab case.
    long: CommandName

    /// Optional single-letter alias without -.
    @pattern("^[A-Za-z]$")
    short: String

    /// Encoding of one value, or of each element for repeated arguments.
    encoding: Encoding
}

enum Encoding {
    TEXT = "text"
    JSON = "json"
    BASE64 = "base64"
}
