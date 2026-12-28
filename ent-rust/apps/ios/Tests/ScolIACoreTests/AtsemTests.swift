import XCTest
@testable import ScolIACore

/// Premier degré, « Ma classe » de l'ATSEM (socle 50, L35) : miroir de `AtsemTest.kt`, sur les fixtures `contrat/mobile/atsem/`.
final class AtsemTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func ctx(_ profil: Profil, enseigne: Bool = false, _ actions: [String] = []) -> ContexteModule {
        ContexteModule(profil: profil, droits: actions.map { Droit(action: $0, portee: "etablissement") }, enseigne: enseigne, dejaVisibles: [])
    }

    func testVisibleDuPersonnelQuiNaPasLEcranEcole() {
        XCTAssertTrue(Atsem.declaration.visiblePour(ctx(.personnel)))
        XCTAssertFalse(Atsem.declaration.visiblePour(ctx(.personnel, enseigne: true)))
        XCTAssertFalse(Atsem.declaration.visiblePour(ctx(.personnel, ["appel.faire_tout"])))
        XCTAssertFalse(Atsem.declaration.visiblePour(ctx(.famille)))
        XCTAssertFalse(Atsem.declaration.visiblePour(ctx(.eleve)))
        XCTAssertEqual(Module.atsem.ordre, 103)
        for e in [true, false] {
            for a in [[], ["appel.faire_tout"], ["cahier.viser"]] as [[String]] {
                let c = ctx(.personnel, enseigne: e, a)
                XCTAssertFalse(Atsem.declaration.visiblePour(c) && Ecole.declaration.visiblePour(c))
            }
        }
    }

    func testResumeEtOrdre() {
        let a = ClasseAtsem(classeId: "c2", libelle: "MS B", eleves: [EleveAtsem(prenom: "Léo", nom: "Martin"), EleveAtsem(prenom: "Nora", nom: "Durand")])
        let b = ClasseAtsem(classeId: "c1", libelle: "GS A", eleves: [])
        XCTAssertEqual(Atsem.resume(b), "Aucun élève")
        XCTAssertEqual(Atsem.resume(a), "2 élèves")
        let o = Atsem.ordonnees([a, b])
        XCTAssertEqual(o.map(\.libelle), ["GS A", "MS B"])
        XCTAssertEqual(Atsem.nomComplet(o[1].eleves[0]), "Nora Durand")
    }

    func testFixtureDuContratDecodeeParLeVraiClient() async throws {
        try await ContratModule.verifier("atsem", cas: ["classes": { _ = try await $0.classesAtsem() }])
    }

    func testLectureDecodee() async throws {
        let s = FauxServeur(["GET /ecoles/atsem/classes": (200, #"[{"classe_id":"c1","libelle":"PS-MS A","eleves":[{"prenom":"Nora","nom":"Durand"}]}]"#)])
        let l = try await client(s).classesAtsem()
        XCTAssertEqual(l.first?.libelle, "PS-MS A")
        XCTAssertEqual(l.first?.eleves.first?.nom, "Durand")
    }
}
