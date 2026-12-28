import XCTest
@testable import ScolIACore

final class AssistantPlansTests: XCTestCase {
    func testLAvancementEtLEtapeCourante() {
        let p = PlanIa(id: "p", etapes: [
            EtapePlanIa(rang: 1, etat: "executee", brouillonId: nil),
            EtapePlanIa(rang: 2, etat: "preparee", brouillonId: "c"),
        ])
        XCTAssertEqual(PlansIa.avancement(p), "1 message envoyé sur 2")
        XCTAssertEqual(PlansIa.courante(p)?.brouillonId, "c")
    }
}
