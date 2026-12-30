import XCTest
@testable import ScolIACore

/// Appel hors ligne (socle 12, AS10) : miroir de `AppelHorsLigneTest.kt`.
final class AppelHorsLigneTests: XCTestCase {
    private final class Compteur: @unchecked Sendable { var n = 0 }

    private func journal() -> JournalAppelHorsLigne {
        let c = Compteur()
        return JournalAppelHorsLigne(identifiant: { c.n += 1; return "op-\(c.n)" }, maintenant: { "2026-10-12T08:04:00Z" })
    }

    func testLesGestesSontNotesDansLOrdreSansDoublonImmediat() {
        var j = journal()
        j.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: 3)
        j.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: 3)
        j.noter(appelId: "a1", eleveId: "e2", etat: "retard", versionBase: 1, minutes: 7)
        j.noter(appelId: "a1", eleveId: "e1", etat: "present", versionBase: 3)
        XCTAssertEqual(j.enAttente("a1").map(\.operationId), ["op-1", "op-2", "op-3"])
        XCTAssertEqual(AppelHorsLigne.libelleEnAttente(j.nbEnAttente()), "3 gestes enregistrés sur le téléphone, non envoyés.")
        XCTAssertEqual(AppelHorsLigne.libelleEnAttente(0), "Rien en attente.")
    }

    func testLeLotPartEnJsonEtLaReponseVideLeJournal() throws {
        var j = journal()
        XCTAssertNil(j.corps(appelId: "a1"))
        j.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: 3)
        j.noter(appelId: "a1", eleveId: "e2", etat: "localise", versionBase: nil, lieuCode: "infirmerie")
        let corps = try XCTUnwrap(j.corps(appelId: "a1", valider: true, confirmeNonPointes: true))
        let texte = String(data: try ApiClient.encodeur.encode(corps), encoding: .utf8) ?? ""
        XCTAssertTrue(texte.contains("\"operation_id\":\"op-1\"") && texte.contains("\"version_base\":3") && texte.contains("\"confirme_non_pointes\":true"))
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let r = try d.decode(ReponseLotAppel.self, from: """
        {"resultats":[{"operation_id":"op-1","resultat":"appliquee","raison_code":null,"rejouee":false},
         {"operation_id":"op-2","resultat":"conflit","raison_code":"ligne_modifiee","rejouee":false}],"valide":true}
        """.data(using: .utf8)!)
        let bilan = j.appliquerReponse(appelId: "a1", r)
        XCTAssertEqual(bilan, BilanLot(envoyees: 2, conflits: 1, refusees: 0, valide: true))
        XCTAssertEqual(AppelHorsLigne.libelleBilan(bilan), "2 gestes envoyés : appel validé, 1 à trancher par la vie scolaire.")
        XCTAssertEqual(j.nbEnAttente(), 0)
        XCTAssertEqual(j.appelsEnAttente(), [])
    }

    func testUneReponsePartielleGardeLeResteEtLaPersistanceEstFidele() throws {
        var j = journal()
        j.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: 1)
        j.noter(appelId: "a1", eleveId: "e2", etat: "absent", versionBase: 1)
        _ = j.appliquerReponse(appelId: "a1", ReponseLotAppel(resultats: [ResultatOperationAppel(operationId: "op-1", resultat: "refusee", raisonCode: "trop_ancienne")]))
        XCTAssertEqual(j.enAttente("a1").map(\.operationId), ["op-2"])
        var copie = journal()
        try copie.importer(try j.exporter())
        XCTAssertEqual(copie.enAttente("a1"), j.enAttente("a1"))
        copie.toutEffacer()
        XCTAssertEqual(copie.nbEnAttente(), 0)
        XCTAssertEqual(AppelHorsLigne.libelleBilan(BilanLot(envoyees: 1, conflits: 0, refusees: 1, valide: false)), "1 geste envoyé : 1 refusé.")
    }

    func testLaFeuillePrepareeSOuvreSansReseauEtLaValidationAttendLeRetour() throws {
        var j = journal()
        let p = AppelPrepare(creneauId: "c1", jour: "2026-10-12", heureDebut: "08:00:00", heureFin: "09:00:00", classe: "4B", matiereLibelle: "EPS",
                             eleves: [ElevePrepare(eleveId: "e1", eleveLabel: "Léa Martin"), ElevePrepare(eleveId: "e2", eleveLabel: "Tom Petit")])
        let id = AppelHorsLigne.idLocal("c1", "2026-10-12")
        XCTAssertTrue(AppelHorsLigne.estLocal(id))
        XCTAssertEqual(AppelHorsLigne.appelLocal(p, j).lignes.map(\.etat), ["present", "present"])

        // Tous présents : la validation seule est gardée, et le lot part même sans geste.
        j.demanderValidation(id)
        XCTAssertEqual(j.nbEnAttente(), 1)
        XCTAssertNotNil(try XCTUnwrap(j.corps(appelId: id)).valider)

        j.noter(appelId: id, eleveId: "e2", etat: "absent", versionBase: nil)
        XCTAssertEqual(AppelHorsLigne.appelLocal(p, j).lignes.map(\.etat), ["present", "absent"])

        // Le journal survit au redémarrage, puis passe sous l'identifiant du serveur.
        var relu = journal()
        try relu.importer(try j.exporter())
        relu.renommer(id, "a9")
        XCTAssertEqual(relu.appelsEnAttente(), ["a9"])
        XCTAssertTrue(relu.validationDemandee("a9"))
        _ = relu.appliquerReponse(appelId: "a9", ReponseLotAppel(resultats: [ResultatOperationAppel(operationId: relu.enAttente("a9")[0].operationId, resultat: "appliquee")], valide: true))
        XCTAssertEqual(relu.nbEnAttente(), 0)
    }
}
