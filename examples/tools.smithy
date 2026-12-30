$version: "2.0"

namespace demo

use smithplates.cli#arg
use smithplates.cli#command
use smithplates.cli#flag
use smithplates.cli#option

service Tools {
    version: "1"
    operations: [PutItem, GetItem, ReadItem, DeleteItem]
}

@command(path: ["items", "put"])
@idempotent
@http(method: "PUT", uri: "/items/{key}", code: 200)
operation PutItem {
    input := {
        @required
        @arg(position: 1)
        @httpLabel
        key: String

        @option(long: "detail", short: "d", encoding: "json")
        detail: Document

        @option(long: "payload", encoding: "base64")
        payload: Blob

        @option(long: "tag", short: "t")
        tags: Tags

        @flag(short: "n")
        dryRun: Boolean
    }
    output := {
        @required
        key: String

        @required
        accepted: Boolean

        revision: Long
    }
}

list Tags {
    member: String
}

@command(path: ["items", "get"])
@readonly
@http(method: "GET", uri: "/items/{key}/history", code: 200)
operation GetItem {
    input := {
        @required
        @arg(position: 1)
        @httpLabel
        key: String

        @arg(position: 2)
        @httpQuery("revision")
        revision: Long
    }
    output := {
        @required
        key: String

        detail: Document
        payload: Blob
        tags: Tags
    }
}

@readonly
@http(method: "GET", uri: "/items/{key}", code: 200)
operation ReadItem {
    input := {
        @required
        @httpLabel
        key: String

        @httpQuery("limit")
        limit: Integer
    }
    output := {
        @required
        key: String

        value: String
    }
}

@idempotent
@http(method: "DELETE", uri: "/items/{key}", code: 204)
operation DeleteItem {
    input := {
        @required
        @httpLabel
        key: String
    }
}
