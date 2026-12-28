import Foundation

public final class JSONValue {
    // nil represents a failed lookup. A JSON null is stored as NSNull.
    fileprivate let raw: AnyObject?

    // Bridge once so factories and parsed nodes use the same NSNumber casts.
    fileprivate init(_ raw: Any?) { self.raw = raw as AnyObject? }

    public var kind: JSONKind {
        guard let raw else { return .missing }
        if raw is NSNull { return .nullValue }
        if raw is NSString { return .string }
        if let number = raw as? NSNumber {
            // A numeric 0 or 1 also bridges to Bool.
            return CFGetTypeID(number) == CFBooleanGetTypeID() ? .boolean : .number
        }
        return raw is NSArray ? .array : .object
    }

    public var size: Int32? {
        if let array = raw as? NSArray { return Int32(exactly: array.count) }
        if let object = raw as? NSDictionary { return Int32(exactly: object.count) }
        return nil
    }

    public func field(_ key: String) -> JSONValue {
        JSONValue((raw as? NSDictionary)?[key])
    }

    public func element(_ index: Int32) -> JSONValue {
        guard let array = raw as? NSArray, index >= 0, index < array.count else { return JSONValue(nil) }
        return JSONValue(array[Int(index)])
    }

    public var string: String? { raw as? String }
    public var bool: Bool? { kind == .boolean ? raw as? Bool : nil }
    public var int32: Int32? { kind == .number ? raw as? Int32 : nil }
    public var float64: Double? {
        guard kind == .number, let value = (raw as? NSNumber)?.doubleValue, value.isFinite else { return nil }
        return value
    }

    public func iterator() -> any JSONIterator<JSONValue> {
        let array = raw as? NSArray ?? []
        return MetaRuntimeJSONIterator(array.count) { JSONValue(array[$0]) }
    }

    public func members() -> any JSONMembers {
        MetaRuntimeJSONMembers(raw as? NSDictionary ?? [:])
    }
}

private final class MetaRuntimeJSONIterator<T>: JSONIterator {
    private let count: Int
    private let read: (Int) -> T
    private var index = 0

    init(_ count: Int, _ read: @escaping (Int) -> T) {
        self.count = count
        self.read = read
    }

    func hasNext() -> Bool { index < count }
    func next() -> T {
        precondition(hasNext(), "IndexOutOfBounds")
        defer { index += 1 }
        return read(index)
    }
}

private final class MetaRuntimeJSONMembers: JSONMembers {
    private let object: NSDictionary

    init(_ object: NSDictionary) { self.object = object }

    func iterator() -> any JSONIterator<JSONMember> {
        let keys = object.allKeys
        return MetaRuntimeJSONIterator(keys.count) { [object] index in
            let key = keys[index] as! String
            return JSONMember(key: key, value: JSONValue(object[key]))
        }
    }
}

public func parseJSON(_ text: String) -> Result<JSONValue, JSONError> {
    do {
        let raw = try JSONSerialization.jsonObject(with: Data(text.utf8), options: .fragmentsAllowed)
        return .ok(JSONValue(raw))
    } catch {
        return .err(.invalidJSON)
    }
}

public func stringifyJSON(_ value: JSONValue) -> Result<String, JSONError> {
    guard let raw = value.raw else { return .err(.missingValue) }
    do {
        let data = try JSONSerialization.data(withJSONObject: raw, options: .fragmentsAllowed)
        return .ok(String(decoding: data, as: UTF8.self))
    } catch {
        return .err(.encodingFailed)
    }
}

public func jsonNull() -> JSONValue { JSONValue(NSNull()) }
public func jsonString(_ value: String) -> JSONValue { JSONValue(value) }
public func jsonBool(_ value: Bool) -> JSONValue { JSONValue(value) }
public func jsonInt32(_ value: Int32) -> JSONValue { JSONValue(value) }
public func jsonFloat64(_ value: Double) -> Result<JSONValue, JSONError> {
    value.isFinite ? .ok(JSONValue(value)) : .err(.nonFiniteNumber)
}

// Retain the first error even if the caller later overwrites the same key.
private struct MetaRuntimeJSONBuild {
    var failure: JSONError?

    mutating func accept(_ result: Result<JSONValue, JSONError>) -> Any? {
        guard failure == nil else { return nil }
        switch result {
        case .ok(let value):
            if value.raw == nil { failure = .missingValue }
            return value.raw
        case .err(let error):
            failure = error
            return nil
        }
    }

    func finish(_ raw: Any) -> Result<JSONValue, JSONError> {
        if let failure { return .err(failure) }
        return .ok(JSONValue(raw))
    }
}

public final class JSONObjectBuilder {
    fileprivate var storage: [String: Any] = [:]
    fileprivate var state = MetaRuntimeJSONBuild()

    public func put(_ key: String, _ value: String) { storage[key] = value }
    public func put(_ key: String, _ value: Bool) { storage[key] = value }
    public func put(_ key: String, _ value: Int32) { storage[key] = value }
    public func put(_ key: String, _ value: Double) { put(key, jsonFloat64(value)) }
    public func put(_ key: String, _ value: JSONValue) { put(key, .ok(value)) }
    public func put(_ key: String, _ value: Result<JSONValue, JSONError>) {
        if let raw = state.accept(value) { storage[key] = raw }
    }
}

public final class JSONArrayBuilder {
    fileprivate var storage: [Any] = []
    fileprivate var state = MetaRuntimeJSONBuild()

    public func add(_ value: String) { storage.append(value) }
    public func add(_ value: Bool) { storage.append(value) }
    public func add(_ value: Int32) { storage.append(value) }
    public func add(_ value: Double) { add(jsonFloat64(value)) }
    public func add(_ value: JSONValue) { add(.ok(value)) }
    public func add(_ value: Result<JSONValue, JSONError>) {
        if let raw = state.accept(value) { storage.append(raw) }
    }
}

// Bridge the finished container to an immutable snapshot, even if the builder escapes.
public func jsonObject(_ build: (JSONObjectBuilder) -> Void) -> Result<JSONValue, JSONError> {
    let object = JSONObjectBuilder()
    build(object)
    return object.state.finish(object.storage)
}

public func jsonArray(_ build: (JSONArrayBuilder) -> Void) -> Result<JSONValue, JSONError> {
    let array = JSONArrayBuilder()
    build(array)
    return array.state.finish(array.storage)
}
