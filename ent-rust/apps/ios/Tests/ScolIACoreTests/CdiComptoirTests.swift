import XCTest
@testable import ScolIACore

/// Comptoir du CDI mobile (socle 45, BIB9) : miroir de `CdiComptoirTest.kt`.
final class CdiComptoirTests: XCTestCase {
    private let jeton = String(repeating: "ab", count: 32)

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func corps(_ s: FauxServeur) -> String { String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? "" }

    func testLaCarteIdentifieLEmprunteurEtLeJetonVoyageDansLeCorps() async throws {
        let s = FauxServeur([
            "POST /cdi/comptoir/emprunteur": (200, #"{"personne_id":"p1","nom":"Martin","prenom":"Léa","categorie":"eleve_college","max_documents":3,"en_cours":2,"en_retard":1}"#),
            "POST /cdi/comptoir/prets-en-cours": (200, #"""
            [{"id":"a","exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune","ouvert_le":"2026-12-18T10:00:00Z","echeance":"2027-01-08","prolongations":0,"en_retard":false},
             {"id":"b","exemplaire_id":"x2","code_barres":"CDI2","titre":null,"ouvert_le":"2026-11-26T10:00:00Z","echeance":"2026-12-10","prolongations":1,"en_retard":true,"champ_futur":1}]
            """#),
        ])
        let c = client(s)
        let e = try await c.emprunteurCdi(jeton)
        XCTAssertEqual(ComptoirCdi.nomComplet(e), "Léa Martin")
        XCTAssertEqual(ComptoirCdi.libelleCategorie(e.categorie), "Élève de collège")
        XCTAssertEqual(ComptoirCdi.libelleComptes(e), "2 documents sur 3, dont 1 en retard")
        let prets = ComptoirCdi.pretsTries(try await c.pretsEnCoursCdi(jeton))
        XCTAssertEqual(prets.map(\.id), ["b", "a"])
        XCTAssertEqual(ComptoirCdi.libellePret(prets[0]), "Document CDI2 (en retard)")
        XCTAssertEqual(ComptoirCdi.libelleEcheance(prets[0]), "à rendre le 10/12/2026 · prolongé 1 fois")
        // Le jeton est dans le corps des POST, jamais dans une URL.
        XCTAssertTrue(s.recues.allSatisfy { String(data: $0.corps ?? Data(), encoding: .utf8)?.contains(jeton) == true && !$0.url.absoluteString.contains(jeton) })
    }

    func testLePretEnvoieLeMotifSeulementSiOnDeroge() async throws {
        let s = FauxServeur([
            "POST /cdi/prets": (201, #"{"id":"n","exemplaire_id":"x3","code_barres":"CDI3","titre":"Dune","ouvert_le":"2026-12-18T10:05:00Z","echeance":"2027-01-08","prolongations":0,"en_retard":false}"#),
        ])
        let c = client(s)
        _ = try await c.ouvrirPretCdi(OuvrirPretCdiBody(jeton: jeton, codeBarres: "CDI3"), cle: "k1")
        XCTAssertFalse(corps(s).contains("derogation_motif"))
        _ = try await c.ouvrirPretCdi(OuvrirPretCdiBody(jeton: jeton, codeBarres: "CDI3", derogationMotif: "Projet de classe"), cle: "k2")
        XCTAssertTrue(corps(s).contains(#""derogation_motif":"Projet de classe""#))
        XCTAssertTrue(corps(s).contains(#""code_barres":"CDI3""#))
    }

    func testLeRetourEtLaProlongationSeLisentTelsQueLeServeurLesRend() async throws {
        let s = FauxServeur([
            "POST /cdi/retours": (200, #"{"resultat":"rendu","exemplaire_id":"x1","pret_id":"a","en_retard":true}"#),
            "POST /cdi/prets/a/prolongation": (200, #"{"id":"a","exemplaire_id":"x1","code_barres":"CDI1","titre":"Dune","ouvert_le":"2026-12-18T10:00:00Z","echeance":"2027-01-22","prolongations":1,"en_retard":false}"#),
            "GET /cdi/exemplaires/par-code/CDI%201": (200, #"{"id":"x1","notice_id":null,"titre":"Dune","domaine":"cdi","code_barres":"CDI 1","cote":"R HER","localisation":"Salle","etat":"bon","statut":"en_pret"}"#),
        ])
        let c = client(s)
        let r = try await c.retourCdi("CDI1", cle: "k")
        XCTAssertEqual(ComptoirCdi.libelleRetour(r), "Retour enregistré (rendu en retard).")
        XCTAssertEqual(ComptoirCdi.libelleRetour(ResultatRetourCdi(resultat: "rendu")), "Retour enregistré.")
        XCTAssertTrue(ComptoirCdi.libelleRetour(ResultatRetourCdi(resultat: "anomalie")).contains("consigné"))
        XCTAssertEqual(corps(s), #"{"code_barres":"CDI1"}"#)
        let p = try await c.prolongerPretComptoirCdi("a", cle: "k2")
        XCTAssertEqual(ComptoirCdi.libelleEcheance(p), "à rendre le 22/01/2027 · prolongé 1 fois")
        let x = try await c.exemplaireParCodeCdi("CDI 1")
        XCTAssertEqual(ComptoirCdi.libelleStatut(x.statut), "Prêté")
        XCTAssertEqual(ComptoirCdi.libelleExemplaire(x), "Dune")
    }

    func testUnCodeLuEstUneCarteOuUnExemplaire() {
        XCTAssertEqual(ComptoirCdi.classer("  \(jeton.uppercased()) "), .carte(jeton))
        XCTAssertEqual(ComptoirCdi.classer(jeton)?.description, "carte(…)")
        XCTAssertEqual(ComptoirCdi.classer("CDI000012"), .exemplaire("CDI000012"))
        XCTAssertNil(ComptoirCdi.classer(""))
        XCTAssertNil(ComptoirCdi.classer("deux mots"))
        XCTAssertNil(ComptoirCdi.classer(String(repeating: "x", count: 129)))
        XCTAssertNil(ComptoirCdi.classer("a\nb"))
    }

    func testLaDerogationExigeUnMotifEtNeSeProposeQueSurUnRefusDerogeable() {
        XCTAssertNil(ComptoirCdi.motifDerogation("ab"))
        XCTAssertNil(ComptoirCdi.motifDerogation("   "))
        XCTAssertNil(ComptoirCdi.motifDerogation("a\nb et c"))
        XCTAssertNil(ComptoirCdi.motifDerogation(String(repeating: "x", count: 301)))
        XCTAssertEqual(ComptoirCdi.motifDerogation("  Projet de classe "), "Projet de classe")
        let retard = ErreurApi.refus(409, "l'emprunteur a un document en retard : le rendre, ou déroger avec un motif")
        let pris = ErreurApi.refus(409, "l'exemplaire est déjà prêté : enregistrer son retour")
        let codee = ErreurApi.codee(409, ErreurCodee(code: "conflit", message: "nombre maximum de documents atteint : déroger avec un motif"))
        let enCours = ErreurApi.codee(409, ErreurCodee(code: "idempotence.en_cours", message: "déroger"))
        XCTAssertTrue(ComptoirCdi.derogationPossible(retard))
        XCTAssertTrue(ComptoirCdi.derogationPossible(codee))
        XCTAssertFalse(ComptoirCdi.derogationPossible(pris))
        XCTAssertFalse(ComptoirCdi.derogationPossible(enCours))
        XCTAssertFalse(ComptoirCdi.derogationPossible(ErreurApi.refus(400, "déroger")))
        XCTAssertFalse(ComptoirCdi.derogationPossible(ErreurApi.interdit("non")))
    }

    func testLeComptoirSeMontreAuPersonnelQuiPeutPreter() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "cdi.preter", portee: "etablissement")]).contient(.cdiComptoir))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cdi.lire", portee: "etablissement")]).contient(.cdiComptoir))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "e9"), droits: [Droit(action: "cdi.preter", portee: "etablissement")]).contient(.cdiComptoir))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.cdiComptoir))
        XCTAssertEqual(ComptoirCdi.prefixeChemins, "/cdi/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let jeton = self.jeton
        try await ContratModule.verifier("cdi_comptoir", cas: [
            "emprunteur": { _ = try await $0.emprunteurCdi(jeton) },
            "prets_en_cours": { _ = try await $0.pretsEnCoursCdi(jeton) },
            "pret_ouvrir": { _ = try await $0.ouvrirPretCdi(OuvrirPretCdiBody(jeton: jeton, codeBarres: "CDI000003"), cle: "k") },
            "retour": { _ = try await $0.retourCdi("CDI000001", cle: "k") },
            "prolongation": { _ = try await $0.prolongerPretComptoirCdi("p1", cle: "k") },
            "exemplaire_par_code": { _ = try await $0.exemplaireParCodeCdi("CDI000003") },
        ])
    }
}
