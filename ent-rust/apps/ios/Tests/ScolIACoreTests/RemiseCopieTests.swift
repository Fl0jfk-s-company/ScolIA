import XCTest
@testable import ScolIACore

/// Rendre un travail en ligne (cahier de textes, socle 20, C5) : miroir de `RemiseCopieTest.kt`.
final class RemiseCopieTests: XCTestCase {
    func me(_ role: String, eleveId: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleveId, passkeyCount: 1, portee: "complete")
    }

    func ligne(_ id: String, genre: String = "travail", rendu: String? = "en_ligne", jour: String = "2026-12-21", heure: String? = "18:00", statut: String? = "a_faire", prolonge: Bool = false) -> LigneAgendaRemise {
        LigneAgendaRemise(genre: genre, id: id, matiere: "Potions", titre: "Fiche \(id)", jour: jour, heure: heure, rendu: rendu, statut: statut, echeanceProlongee: prolonge)
    }

    func remise(_ etat: String = "brouillon", peut: Bool = true, nbDepots: Int = 0, retour: RetourCopie? = nil) -> RemiseLue {
        RemiseLue(
            travailId: "t1", titre: "Fiche de potions", etat: etat, statut: "a_faire", echeanceJour: "2026-12-21", echeanceHeure: "18:00:00",
            peutDeposer: peut, raisonFermeture: peut ? nil : "Le dépôt est clos.", brouillon: BrouillonCopie(texte: "Début"),
            depots: nbDepots > 0 ? [AccuseCopie(numero: 1, recuJour: "2026-12-21", recuHeure: "17:42:05", texte: "Réponse déposée", courant: true)] : [],
            nbDepots: nbDepots, retour: retour)
    }

    func testModulePourLEleveSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleveId: "x1"), droits: []).contient(.remiseCopie))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.remiseCopie), "la famille ne lit jamais les dépôts")
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.remiseCopie))
    }

    func testTravauxARendreEnLigneDansLOrdre() {
        let a = AgendaRemises(lignes: [
            ligne("c", jour: "2026-12-23"),
            ligne("a", jour: "2026-12-21", heure: "08:00"),
            ligne("b", jour: "2026-12-21", heure: "18:00"),
            ligne("eval", genre: "evaluation"),
            ligne("classe", rendu: "en_classe"),
            ligne("rien", rendu: "aucun"),
        ])
        XCTAssertEqual(RemiseCopie.aRendre(a).map(\.id), ["a", "b", "c"])
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        let jour = cal.date(from: DateComponents(year: 2026, month: 12, day: 18))!
        let p = RemiseCopie.periode(jour, calendrier: cal)
        XCTAssertEqual(p.du, "2026-12-04")
        XCTAssertEqual(p.au, "2027-01-15")
    }

    func testLignesEtDatesEnClair() {
        XCTAssertEqual(RemiseCopie.detail(ligne("a")), "Potions · À rendre · pour le 21/12/2026 à 18h00")
        XCTAssertEqual(RemiseCopie.detail(ligne("a", heure: nil, statut: "en_retard", prolonge: true)), "Potions · En retard · pour le 21/12/2026 · délai accordé")
        XCTAssertEqual(RemiseCopie.echeance(remise()), "À rendre avant le 21/12/2026 à 18h00")
        XCTAssertEqual(RemiseCopie.libelleEtat("brouillon"), "Brouillon enregistré, pas encore déposé")
        XCTAssertEqual(RemiseCopie.libelleStatut("retour_disponible"), "Retour disponible")
        XCTAssertEqual(RemiseCopie.accuse(AccuseCopie(numero: 1, recuJour: "2026-12-21", recuHeure: "17:42:05")), "Dépôt n° 1 reçu le 21/12/2026 à 17h42")
        XCTAssertEqual(RemiseCopie.accuse(AccuseCopie(numero: 2, recuJour: "2026-12-21", recuHeure: "18:05:00", enRetard: true)), "Dépôt n° 2 reçu le 21/12/2026 à 18h05 (en retard)")
        XCTAssertEqual(RemiseCopie.jour("illisible"), "illisible")
    }

    func testSaisieValideeAvantEnvoi() {
        XCTAssertEqual(RemiseCopie.erreurTexte("  "), "Écrivez votre réponse avant de la déposer.")
        XCTAssertNil(RemiseCopie.erreurTexte("Ma réponse"))
        XCTAssertNotNil(RemiseCopie.erreurTexte(String(repeating: "x", count: RemiseCopie.texteMax + 1)))
        XCTAssertNil(RemiseCopie.corps(texte: "", commentaire: "", pourDepot: true), "un dépôt vide est refusé")
        XCTAssertEqual(RemiseCopie.corps(texte: "  ", commentaire: "", pourDepot: false), CorpsCopie(texte: nil, commentaire: nil), "un brouillon vide est permis")
        XCTAssertEqual(RemiseCopie.corps(texte: " Ma réponse ", commentaire: " Merci ", pourDepot: true), CorpsCopie(texte: "Ma réponse", commentaire: "Merci"))
        XCTAssertEqual(RemiseCopie.corps(texte: "Ma réponse", commentaire: "  ", pourDepot: true), CorpsCopie(texte: "Ma réponse", commentaire: nil))
        XCTAssertNil(RemiseCopie.corps(texte: "ok", commentaire: String(repeating: "x", count: RemiseCopie.commentaireMax + 1), pourDepot: true))
        XCTAssertNotNil(RemiseCopie.erreurDelai(String(repeating: "x", count: RemiseCopie.messageDelaiMax + 1)))
        XCTAssertEqual(RemiseCopie.texteInitial(remise()), "Début")
        let sansBrouillon = RemiseLue(travailId: "t1", brouillon: nil, depots: [AccuseCopie(numero: 1, texte: "Réponse déposée", courant: true)], nbDepots: 1)
        XCTAssertEqual(RemiseCopie.texteInitial(sansBrouillon), "Réponse déposée")
        XCTAssertTrue(RemiseCopie.confirmationDepot(remise(nbDepots: 1)).contains("remplacera le précédent"))
        XCTAssertFalse(RemiseCopie.confirmationDepot(remise()).contains("remplacera"))
        var avecFichiers = remise(nbDepots: 1)
        avecFichiers = RemiseLue(travailId: avecFichiers.travailId, titre: avecFichiers.titre, etat: avecFichiers.etat, statut: avecFichiers.statut, echeanceJour: avecFichiers.echeanceJour, echeanceHeure: avecFichiers.echeanceHeure, peutDeposer: true, brouillon: avecFichiers.brouillon, depots: [AccuseCopie(numero: 1, recuJour: "2026-12-21", recuHeure: "17:42:05", nbFichiers: 2, texte: "Réponse déposée", courant: true)], nbDepots: 1)
        XCTAssertTrue(RemiseCopie.confirmationDepot(avecFichiers).contains("2 fichier(s)"))
        XCTAssertFalse(RemiseCopie.confirmationDepot(remise(nbDepots: 1)).contains("fichier(s)"))
        XCTAssertTrue(RemiseCopie.brouillonPossible(remise("brouillon")))
        XCTAssertFalse(RemiseCopie.brouillonPossible(remise("deposee")))
        XCTAssertEqual(RemiseCopie.famille("t1"), "copie:t1:")
    }

    func testRetourSansNoteInventee() {
        XCTAssertEqual(RemiseCopie.note(RetourCopie(noteValeur: 15.5, noteSur: 20)), "15,5 / 20")
        XCTAssertEqual(RemiseCopie.note(RetourCopie(noteValeur: 12, noteSur: 20)), "12 / 20")
        XCTAssertEqual(RemiseCopie.note(RetourCopie(noteStatut: "dispense")), "Dispensé")
        XCTAssertNil(RemiseCopie.note(RetourCopie(commentaire: "Bon travail")), "pas de note choisie : rien n'est affiché")
        XCTAssertEqual(RemiseCopie.libelleNiveau("partiel"), "Partiellement atteint")
        XCTAssertEqual(RemiseCopie.libelleDelai(DelaiCopie(etat: "ouverte")), "Demande de délai envoyée, en attente de réponse.")
        XCTAssertEqual(RemiseCopie.libelleDelai(DelaiCopie(etat: "acceptee")), "Délai accordé.")
    }

    func testRoutesAppeleesEtCorpsEnvoyes() async throws {
        let remiseJson = #"{"travail_id":"t1","eleve_id":"e","titre":"Fiche","rendu":"en_ligne","etat":"brouillon","echeance_jour":"2026-12-21","echeance_heure":"18:00:00","peut_deposer":true,"depots":[],"nb_depots":0}"#
        let accuse = #"{"depot_id":"d","numero":1,"recu_jour":"2026-12-21","recu_heure":"17:42:05","nb_fichiers":0,"courant":true,"en_retard":false}"#
        let s = FauxServeur([
            "GET /cahier/c3/agenda?du=2026-12-04&au=2027-01-15": (200, #"{"eleve_id":"e","lignes":[{"genre":"travail","id":"t1","titre":"Fiche","jour":"2026-12-21","rendu":"en_ligne"}]}"#),
            "GET /cahier/c5/travaux/t1/remise": (200, remiseJson),
            "PUT /cahier/c5/travaux/t1/brouillon": (200, remiseJson),
            "POST /cahier/c5/travaux/t1/depot": (201, accuse),
            "POST /cahier/c5/travaux/t1/delai": (200, #"{"id":"x","etat":"ouverte","message":"Panne","cree_le":"2026-12-21T16:00:00Z"}"#),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let agenda = try await c.agendaRemises(du: "2026-12-04", au: "2027-01-15")
        XCTAssertEqual(RemiseCopie.aRendre(agenda).first?.id, "t1")
        let r = try await c.remise("t1")
        XCTAssertEqual(r.titre, "Fiche")
        _ = try await c.enregistrerBrouillon("t1", CorpsCopie(texte: "Début"))
        let a = try await c.deposerCopie("t1", CorpsCopie(texte: "Réponse", commentaire: "Merci"))
        XCTAssertEqual(a.numero, 1)
        let d = try await c.demanderDelai("t1", message: " Panne ")
        XCTAssertEqual(d.etat, "ouverte")
        let corps = s.recues.filter { $0.methode != "GET" }.map { String(decoding: $0.corps ?? Data(), as: UTF8.self) }
        XCTAssertEqual(corps[0], #"{"texte":"Début"}"#)
        XCTAssertEqual(corps[1], #"{"commentaire":"Merci","texte":"Réponse"}"#)
        XCTAssertEqual(corps[2], #"{"message":"Panne"}"#)
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let id = "00000000-0000-0000-0000-000000000001"
        try await ContratModule.verifier("remise_copie", cas: [
            "agenda": { _ = try await $0.agendaRemises(du: "2026-12-07", au: "2027-01-15") },
            "remise": { _ = try await $0.remise(id) },
            "remise_avec_retour": { _ = try await $0.remise(id) },
            "brouillon": { _ = try await $0.enregistrerBrouillon(id, CorpsCopie(texte: "Début")) },
            "depot": { _ = try await $0.deposerCopie(id, CorpsCopie(texte: "Réponse")) },
            "delai": { _ = try await $0.demanderDelai(id, message: "Panne de connexion") },
        ])
    }
}
