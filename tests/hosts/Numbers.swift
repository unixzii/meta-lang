import Numbers

let byte: UInt8 = lowByte(-1)
precondition(byte == 255 && lowByte(256) == 0 && lowByte(-257) == 255)
precondition(widen(byte) == 255 && byteOr(nil) == 255)
precondition(classify(0) == -1 && classify(128) == 0 && classify(255) == 1)
for a in 0...255 {
    for b in 1...255 {
        let numerator = ((a + b) * 3 - 1) % 256
        precondition(Int(byteMath(UInt8(a), UInt8(b))) == (numerator / b + a % b) % 256)
    }
}

let limit: Float = 16_777_216
precondition(precise(Double(limit)) == 1 && increment(limit) == 0)
precondition(narrow(Double(limit) + 1) == limit)
precondition(rounded(-0.0).sign == .minus && rounded(.nan).isNaN)
precondition(narrow(.greatestFiniteMagnitude) == .infinity)
precondition(normalized(1) == Float(1) / 255 && literals().gain == Float(0.1))
precondition(mix(Sample(channel: 3, gain: 0.1), -0.3) == 0)
precondition(contextual(0.5, 30))
precondition(readGain { 0.25 } == 0.25 && readGain { nil } == 0)
precondition(byteReader()(255) == 255)
let meter = Meter()
meter.gain = limit
precondition(meter.update(-limit) == 0)
precondition(kinds() == 1234)
print("numbers", byte, Int(increment(limit)))
