import Foundation
import Testing

@testable import MultishellAppCore
@testable import MultishellCore

@Suite
struct ArrayProjectLabelsTests {
  @Test func pickerLabelsUseThePathOnlyWhenNamesCollide() {
    let home = FileManager.default.homeDirectoryForCurrentUser.path
    let projects = [
      Project(folder: URL(fileURLWithPath: "\(home)/Work/api")),
      Project(folder: URL(fileURLWithPath: "/srv/clients/acme/api")),
      Project(folder: URL(fileURLWithPath: "\(home)/Work/web")),
    ]

    let labels = projects.pickerLabels

    #expect(labels[projects[0].id] == "api  (~/Work/api)")
    #expect(labels[projects[1].id] == "api  (/srv/clients/acme/api)")
    #expect(labels[projects[2].id] == "web")
  }

  @Test func aRepeatedProjectDoesNotTrapTheLabels() {
    let project = Project(folder: URL(fileURLWithPath: "/repos/demo"))
    let labels = [project, project].pickerLabels
    #expect(labels == [project.id: "demo  (/repos/demo)"])
  }
}
