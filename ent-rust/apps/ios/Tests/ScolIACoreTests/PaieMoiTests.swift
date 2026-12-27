import XCTest
@testable import ScolIACore

/// « Mon espace RH » (socle 49, RH-S1), miroir de `PaieMoiTest.kt` : fixtures `contrat/mobile/paie_moi/` (identiques à ce que
/// sérialise `ent-types`, test `paie_moi`), requêtes émises, liste blanche, textes.
final class PaieMoiTests: XCTestCase {
    static let dossier: URL = {
        if let d = ProcessInfo.processInfo.environment["SCOLIA_CONTRAT"], !d.isEmpty {
            return URL(fileURLWithPath: d).appendingPathComponent("paie_moi")
        }
        var u = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { u.deleteLastPathComponent() }
        return u.appendingPathComponent("contrat/mobile/paie_moi")
    }()

    func fixture(_ nom: String) throws -> String {
        try String(contentsOf: Self.dossier.appendingPathComponent("\(nom).json"), encoding: .utf8)
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func testEcheancesDecodeesEtTriees() async throws {
        let s = FauxServeur(["GET /rh/moi/echeances": (200, try fixture("echeances"))])
        let l = try await client(s).paieMesEcheances()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieMoi.libelleNiveau(l[0].niveau), "Dépassée")
        XCTAssertEqual(PaieMoi.phraseDelai(l[0].joursRestants), "En retard de 6 jours")
        XCTAssertEqual(PaieMoi.libelleNature(l[1].nature), "Fin de période d'essai")
        XCTAssertEqual(PaieMoi.phraseDelai(l[1].joursRestants), "Dans 8 jours")
        XCTAssertEqual(PaieMoi.trierEcheances(l.reversed()).map(\.le), l.map(\.le))
        XCTAssertEqual(PaieMoi.date(l[1].le), "15 décembre 2026")
    }

    func testVisitesDecodeesSansAvis() async throws {
        let s = FauxServeur(["GET /rh/moi/visites": (200, try fixture("visites"))])
        let l = try await client(s).paieMesVisites()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieMoi.libelleMotif(l[0].motif), "Visite périodique")
        XCTAssertEqual(PaieMoi.detailVisite(l[0]), "Prévue le 20 décembre 2026")
        XCTAssertEqual(PaieMoi.detailVisite(l[1]), "Réalisée le 3 novembre 2026")
        XCTAssertFalse(try fixture("visites").contains("avis"))
    }

    func testFormationsObligatoiresDecodeesEtDites() async throws {
        let s = FauxServeur(["GET /rh/moi/obligations": (200, try fixture("obligations"))])
        let l = try await client(s).paieMesObligations()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(PaieMoi.libelleFormation(l[0].typeHabilitation), "Sauveteur secouriste du travail")
        XCTAssertEqual(PaieMoi.phraseFormation(l[0]), "À recycler avant le 10 janvier 2027")
        XCTAssertEqual(PaieMoi.libelleSituation(l[1].statut), "Manquante")
        XCTAssertEqual(PaieMoi.phraseFormation(l[1]), "Aucune attestation")
    }

    func testChaqueRequeteEstDansLaListeBlanche() async throws {
        let s = FauxServeur([
            "GET /rh/moi/echeances": (200, try fixture("echeances")),
            "GET /rh/moi/visites": (200, try fixture("visites")),
        ])
        let c = client(s)
        _ = try await c.paieMesEcheances()
        _ = try await c.paieMesVisites()
        let texte = try String(contentsOf: Self.dossier.appendingPathComponent("routes.txt"), encoding: .utf8)
        let liste = texte.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }
        for r in s.recues {
            let chemin = String(r.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count))
            XCTAssertTrue(liste.contains("\(r.methode) \(chemin)"), "hors liste : \(r.methode) \(chemin)")
            XCTAssertEqual(r.methode, "GET", "lecture seule")
        }
    }

    func testDemandeIbanConfirmeeParMotDePasse() async throws {
        let s = FauxServeur(["POST /rh/moi/iban/s1": (201, "")])
        try await client(s).paieDemanderMonIban(salarieId: "s1", iban: " FR7630006000011234567890189 ", motDePasse: "secret")
        XCTAssertEqual(s.recues.first?.methode, "POST")
    }

    func testPhrasesLimites() {
        XCTAssertEqual(PaieMoi.phraseDelai(0), "Aujourd'hui")
        XCTAssertEqual(PaieMoi.phraseDelai(1), "Demain")
        XCTAssertEqual(PaieMoi.phraseDelai(-1), "En retard d'un jour")
        XCTAssertEqual(PaieMoi.libelleNature("inconnue"), "Échéance")
        XCTAssertEqual(PaieMoi.date("pas une date"), "pas une date")
        XCTAssertEqual(PaieMoi.detailVisite(MaVisite(motif: "periodique", etat: "a_demander")), "")
    }
}
