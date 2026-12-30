$version: "2.0"

namespace demo.store

use smithplates.cli#arg
use smithplates.cli#option
use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlDeriveDelete
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlService
service Catalog {
    version: "1"
    operations: [FindItem, DeleteItem]
}

@sqlTable(name: "items")
structure Item {
    @required
    @sqlPrimaryKey
    @arg(position: 1)
    ownerId: String

    @required
    @sqlPrimaryKey
    @option(short: "i")
    itemId: Integer

    @required
    title: String

    archived: Boolean
}

@readonly
@sqlDeriveSelectOne(targetTable: "demo.store#Item")
operation FindItem {
    input: DerivedStruct
    output: Item
}

@sqlDeriveDelete(targetTable: "demo.store#Item")
operation DeleteItem {
    input: DerivedStruct
    output := {
        @required
        deleted: Boolean
    }
}
