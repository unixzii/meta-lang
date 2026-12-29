# JSON documents

Use `import JSON` to read a document, build a new one by hand or write any
subtree as JSON text. The module uses the host parser and encoder. It has
no dependency on Collections.

```meta
import JSON

export func userSummary(text: String) -> Result<String, JSONError> {
    switch parseJSON(text) {
        case .err(error): return .err(error)
        case .ok(root):
            return stringifyJSONObject { output in
                output["first"] = root["users"][0]["name"].string ?? "Anonymous"
                output["ids"] = jsonArray { ids in
                    for user in root["users"] {
                        ids.add(user["id"])
                    }
                }
            }
    }
}
```

For `{"users":[{"name":"Ada","id":7},{"id":8}]}`, the result contains
`{"first":"Ada","ids":[7,8]}`. If either user lacks an ID the result is
`.err(.missingValue)`. An explicit `"id":null` contributes a JSON null.

## Read a node

`parseJSON(text)` returns `Result<JSONValue, JSONError>`. Every successful
node is read-only. The root can be a scalar, including null.

| Expression | Behavior |
| --- | --- |
| `node["0"]` | Read object field `"0"` via `field(String)`. |
| `node[0]` | Read the first array element via `element(Int32)`. |
| `node.kind` | One of `.object`, `.array`, `.string`, `.number`, `.boolean`, `.nullValue` or `.missing`. |
| `node.size` | Object or array size as `Int32?`, otherwise `null`. |
| `node.string`, `node.bool` | Optional string or boolean, with no coercion. |
| `node.int32`, `node.float64` | Optional exact Int32 or finite Float64. An integral number such as `1.0` can be read as `1`. |
| `for item in node` | Visit array elements in order. Other kinds give an empty iteration. |
| `for member in node.members()` | Visit object fields as `member.key` and `member.value` in unspecified order. Other kinds give an empty iteration. |

The loops use the concrete `JSONIterator<JSONValue>` and
`JSONIterator<JSONMember>` cursors. To advance a cursor manually, bind
it with `let` and call `next()` only while `hasNext()` is true. Assigning a
cursor to a second binding shares its position. Call `iterator()` again to
start an independent traversal.

A missing key, an out-of-bounds index or a mismatched container produces
a node of kind `.missing`. Further subscripts keep returning missing nodes.
Check `kind` to distinguish these from explicit JSON nulls. Scalar properties
return Meta `null` for either case and for values of the wrong type.

## Build and write

`jsonObject` and `jsonArray` run the closure synchronously and return
`Result<JSONValue, JSONError>`. The returned document is a snapshot. Later
writes through a retained builder cannot change it.

```meta
func profile(name: String, permissions: JSONValue) -> Result<JSONValue, JSONError> {
    return jsonObject { obj in
        obj["name"] = name
        obj.put("active", true)
        obj["permissions"] = permissions
        obj["history"] = jsonArray { items in
            items.add(42)
            items.add(0.5)
            items.add(jsonNull())
            items.add(jsonObject { entry in entry["name"] = name })
        }
    }
}
```

Use `obj[key] = value` or `obj.put(key, value)` for fields and
`array.add(value)` for elements. Each accepts `String`, `Bool`, `Int32`,
`Float64`, `JSONValue` and `Result<JSONValue, JSONError>`. A successful
child contributes one node. The first error fails the whole build, even if
a later write replaces that key. Otherwise the last write wins. Use
`jsonNull()` to write null or skip the write to omit a field.

`jsonString`, `jsonBool`, `jsonInt32` and `jsonNull` return scalar nodes.
`jsonFloat64` returns a result because non-finite input can fail.
`stringifyJSON(node)` returns `Result<String, JSONError>` for any node.
Use `stringifyJSONObject` or `stringifyJSONArray` to build and encode in
one call. Host applications use the named methods. JavaScript builders
use `put` and `add` for scalars, `putValue` and `addValue` for nodes, and
`putResult` and `addResult` for nested results.

| Error | Cause |
| --- | --- |
| `.invalidJSON` | The host rejected the input or it contained invalid Unicode. |
| `.missingValue` | An absent node was passed to a builder or encoder. |
| `.nonFiniteNumber` | A numeric input was NaN or infinite, or the JS encoder encountered an overflowed number. |
| `.encodingFailed` | The host encoder could not write the document. |

## Portability

JavaScript uses `JSON.parse` and `JSON.stringify`. Swift uses Foundation
`JSONSerialization` with fragment support. Use normalized input with unique
keys. Syntax extensions, nesting limits, Unicode key equivalence and number
precision can differ. Send large identifiers as strings when exact digits
matter. Round trips can change key order, escaping and number spelling.
Compare the decoded data when testing across hosts.
