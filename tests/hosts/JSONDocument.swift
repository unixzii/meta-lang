import Foundation
import JSONDocument

func ok<T>(_ result: JSONDocument.Result<T, JSONError>) -> T {
    guard case .ok(let value) = result else { fatalError("Unexpected error: \(result)") }
    return value
}

func decoded(_ text: String) -> NSObject {
    try! JSONSerialization.jsonObject(with: Data(text.utf8), options: .fragmentsAllowed) as! NSObject
}

let text = #"{"0":"zero","users":[{"name":"\uD83C\uDF19","id":1.0,"active":true,"x":null},{"name":"Lin","id":41}],"fraction":0.5,"large":2147483648}"#
let root = ok(parseJSON(text))
precondition(checkPaths(root))
precondition(checkNumbers())
precondition(decoded(ok(names(text))) == decoded(#"["🌙","Lin"]"#))
let expected = #"""
{
    "text":"last","enabled":false,"count":2,"ratio":0.5,"child":{"name":"Lin","id":41},
    "__proto__":null,"items":["a\nb",false,42,1.5,null,{"name":"🌙"},["zero"]]
}
"""#
precondition(decoded(ok(rebuild(root))) == decoded(expected))
precondition(decoded(ok(scalars())) == decoded(#"["Meta",-1,true,0.25]"#))
for input in ["null", "false", "0", #""a\n\"🌙""#, "[]", "{}"] {
    precondition(decoded(ok(stringifyJSON(ok(parseJSON(input))))) == decoded(input))
}
guard case .err(.invalidJSON) = names("{"),
      case .err(.missingValue) = names(#"{"users":[{}]}"#),
      case .err(.missingValue) = stringifyJSON(root.field("missing")),
      case .err(.missingValue) = nestedFailure(0) else { fatalError("Unexpected error kind") }
for n in [Double.infinity, -.infinity, .nan] {
    guard case .err(.nonFiniteNumber) = nestedFailure(n),
          case .err(.nonFiniteNumber) = jsonFloat64(n) else { fatalError("Non-finite number accepted") }
}

var object: JSONObjectBuilder?
var array: JSONArrayBuilder?
let snapshot = ok(jsonObject { o in
    object = o
    o.put("items", jsonArray { a in
        array = a
        a.add(Int32(1))
    })
})
object?.put("items", false)
array?.add(snapshot)
precondition(decoded(ok(stringifyJSON(snapshot))) == decoded(#"{"items":[1]}"#))
print("json", root.field("users").size!)
