import XCTest
@testable import ScolIACore

/// Fils de classe et de délégués (M8b) : miroir de `FilsClasseTest.kt`.
final class FilsClasseTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testPersonnelEtElevesMaisPasLesFamilles() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: []).contient(.filsClasse))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "x1"), droits: []).contient(.filsClasse))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.filsClasse))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("messagerie_classes", cas: [
            "fils": {
                let l = try await $0.fcFils()
                XCTAssertEqual(FilsClasse.detailFil(l[0]), "Classe 4B · 2 signalement(s) à traiter · Sortie de jeudi")
                XCTAssertNil(l[1].extrait)
            },
            "ouvrables": {
                let l = try await $0.fcOuvrables()
                XCTAssertEqual(l.first?.delegues, 2)
            },
            "detail": {
                let d = try await $0.fcDetail("f1")
                XCTAssertTrue(d.peutModerer && !d.peutEcrire)
                XCTAssertEqual(d.participants.first?.animateur, true)
                XCTAssertEqual(d.raisonLectureSeule, "Ce fil est clos : il reste lisible.")
            },
            "messages": {
                let l = try await $0.fcMessages("f1")
                XCTAssertEqual(l.map(FilsClasse.texte), ["Message retiré ; il disait : Texte signalé"])
            },
            "ouvrir": { _ = try await $0.fcOuvrir(FcOuvrirBody(classeId: "k", nature: "classe", titre: "", message: "Bonjour")) },
            "ecrire": { _ = try await $0.fcEcrire("f1", FcNouveauMessage(id: "m1", corps: "Bonjour")) },
        ])
    }

    func testSaisieControleeAvantEnvoi() {
        XCTAssertNotNil(FilsClasse.erreurMessage("   "))
        XCTAssertNotNil(FilsClasse.erreurMessage(String(repeating: "a", count: FilsClasse.corpsMax + 1)))
        XCTAssertNil(FilsClasse.erreurMessage("Bonjour"))
        XCTAssertEqual(FilsClasse.intentionEnvoi(fil: "f", corps: " a "), FilsClasse.intentionEnvoi(fil: "f", corps: "a"))
    }
}
