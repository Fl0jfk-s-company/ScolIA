import XCTest
@testable import ScolIACore

/// Corriger le dossier de mon enfant : miroir de `PropositionsDossierTest.kt`.
final class PropositionsDossierTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let champs = #"[{"code":"nom_usage","libelle":"Nom d'usage","piece_requise":false,"sensible":false},{"code":"date_naissance","libelle":"Date de naissance","piece_requise":true,"sensible":false},{"code":"prenoms","libelle":"Prénoms","piece_requise":false,"sensible":true}]"#

    let liste = #"[{"id":"p1","statut":"refusee","cree_le":"2026-11-02T10:00:00Z","decision_code":"valeur_incorrecte","decision_motif":"Voir l'acte.","champs":[{"champ":"nom_usage","propose":"Dupont"}]},{"id":"p2","statut":"en_attente","cree_le":"2026-12-20T10:00:00Z","champs":[{"champ":"prenoms","propose":["Léa","Marie"]}]}]"#

    func testChampsDemandablesSansPiece() async throws {
        let s = FauxServeur(["GET /eleves/e1/propositions/champs": (200, champs)])
        let l = PropositionsDossier.demandables(try await client(s).champsSignalables("e1"))
        XCTAssertEqual(l.map(\.code), ["nom_usage", "prenoms"])
    }

    func testSaisieParForme() {
        XCTAssertEqual(PropositionsDossier.valeur("nom_usage", "  ").erreur, "Indiquez la nouvelle valeur.")
        XCTAssertEqual(PropositionsDossier.valeur("nom_usage", " Martin ").valeur, .texte("Martin"))
        XCTAssertEqual(PropositionsDossier.valeur("date_naissance", "2025-02-30").erreur, "Indiquez une date valide (AAAA-MM-JJ).")
        XCTAssertEqual(PropositionsDossier.valeur("date_naissance", "30/09/2012").erreur, "Indiquez une date valide (AAAA-MM-JJ).")
        XCTAssertEqual(PropositionsDossier.valeur("date_naissance", "2024-02-29").valeur, .texte("2024-02-29"))
        XCTAssertEqual(PropositionsDossier.valeur("sexe", "F").valeur, .texte("F"))
        XCTAssertEqual(PropositionsDossier.valeur("sexe", "X").erreur, "Choisissez « Masculin » ou « Féminin ».")
        XCTAssertEqual(PropositionsDossier.valeur("prenoms", "Léa, Marie, ").valeur, .liste(["Léa", "Marie"]))
        XCTAssertEqual(PropositionsDossier.valeur("prenoms", " , ").erreur, "Indiquez au moins un prénom.")
        XCTAssertEqual(PropositionsDossier.valeur("nom_usage", String(repeating: "a", count: 201)).erreur, "La valeur ne peut pas dépasser 200 caractères.")
        XCTAssertEqual(PropositionsDossier.forme("email_eleve"), .email)
        XCTAssertEqual(PropositionsDossier.forme("mobile_eleve"), .tel)
        XCTAssertNil(PropositionsDossier.aide("nom_usage"))
    }

    func testListeTriEtLibelles() async throws {
        let s = FauxServeur(["GET /eleves/e1/propositions": (200, liste)])
        let l = PropositionsDossier.trier(try await client(s).mesPropositionsDossier("e1"))
        XCTAssertEqual(l.map(\.id), ["p2", "p1"])
        let libelles = ["prenoms": "Prénoms", "nom_usage": "Nom d'usage"]
        XCTAssertEqual(PropositionsDossier.titre(l[0], libelles), "Prénoms")
        XCTAssertEqual(PropositionsDossier.detail(l[0]), "En attente de décision · valeur proposée : Léa, Marie")
        XCTAssertEqual(PropositionsDossier.detail(l[1]), "Refusée · valeur proposée : Dupont")
        XCTAssertEqual(PropositionsDossier.precision(l[1]), "La valeur proposée n'a pas pu être retenue. Voir l'acte.")
        XCTAssertTrue(PropositionsDossier.retirable(l[0]))
        XCTAssertFalse(PropositionsDossier.retirable(l[1]))
    }

    func testProposerEtRetirer() async throws {
        let s = FauxServeur([
            "POST /eleves/e1/propositions": (201, #"{"en_attente":{"id":"p3","statut":"en_attente","champs":[]},"champs_identiques":[],"raisons_non_auto":[]}"#),
            "POST /eleves/propositions/p3/retrait": (204, ""),
        ])
        let c = PropositionsDossier.corps("nom_usage", .texte("Martin"), " Merci ")
        let r = try await client(s).proposerCorrection("e1", c, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"champs":{"nom_usage":"Martin"},"commentaire":"Merci"}"#)
        XCTAssertEqual(PropositionsDossier.messageDepot(r), "Votre demande est transmise au secrétariat. Vous verrez sa décision ici.")
        XCTAssertEqual(PropositionsDossier.messageDepot(ResultatDepotProposition()), "Votre demande n'a rien changé : la fiche contient déjà cette valeur.")
        try await client(s).retirerProposition("p3", cle: "k2")
        XCTAssertEqual(s.recues.last?.methode, "POST")
        XCTAssertTrue(PropositionsDossier.intention("e1", c).hasPrefix(PropositionsDossier.famille("e1")))
        XCTAssertEqual(PropositionsDossier.intentionRetrait("p3"), "retrait-proposition:p3")
    }

    func testLeModuleSeMontreAuxFamillesEtAuxEleves() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.propositionsDossier))
        XCTAssertTrue(Capacites.espace(me: me("eleve"), droits: []).contient(.propositionsDossier))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.propositionsDossier))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("propositions_dossier", cas: [
            "champs": { _ = try await $0.champsSignalables("e1") },
            "liste": { _ = try await $0.mesPropositionsDossier("e1") },
            "proposer": { _ = try await $0.proposerCorrection("e1", PropositionsDossier.corps("nom_usage", .texte("Martin"), "")) },
            "retirer": { try await $0.retirerProposition("p1") },
        ])
    }
}
