/// Whether an object names a key twice, compared once escapes are decoded. JSONSerialization
/// keeps the first and the agents' `JSON.parse` the last, so a rewrite kept the ignored one.
enum RepeatedJSONKeys {
  static func occur(in json: String) -> Bool {
    var seen: Set<JSONObjectKeys.Placement> = []
    return JSONObjectKeys.all(in: Array(json.utf8)).contains { key in
      !seen.insert(key.placement).inserted
    }
  }
}
