private func __metaContains(_ source: String, _ needle: String) -> Bool {
    let pattern = Array(needle.utf8)
    if pattern.isEmpty { return true }
    var prefix = Array(repeating: 0, count: pattern.count)
    var matched = 0
    for i in 1..<pattern.count {
        while matched > 0 && pattern[matched] != pattern[i] { matched = prefix[matched - 1] }
        if pattern[matched] == pattern[i] { matched += 1 }
        prefix[i] = matched
    }

    matched = 0
    for byte in source.utf8 {
        while matched > 0 && pattern[matched] != byte { matched = prefix[matched - 1] }
        if pattern[matched] == byte { matched += 1 }
        if matched == pattern.count { return true }
    }
    return false
}

private func __metaSlice(_ source: String, _ start: Int32, _ end: Int32) -> String {
    let scalars = source.unicodeScalars
    precondition(start >= 0 && end >= start && end <= scalars.count, "IndexOutOfBounds")
    let a = scalars.index(scalars.startIndex, offsetBy: Int(start))
    let b = scalars.index(a, offsetBy: Int(end - start))
    return String(scalars[a..<b])
}
