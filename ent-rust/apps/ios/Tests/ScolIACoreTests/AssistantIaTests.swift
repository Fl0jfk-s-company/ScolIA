import XCTest
@testable import ScolIACore

/// Assistant IA mobile (socle 30, CH9b) : miroir de `AssistantIaTest.kt`.
final class AssistantIaTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    let etat = #"""
    {"actif":true,"modele_branche":true,"mention":"m","conservation_jours":30,"champ_futur":1,
     "taches":[{"code":"texte.reformuler","avec_modele":true,"ouverte":true},{"code":"message.preparer","avec_modele":true,"ouverte":false}]}
    """#

    func testLEtatDecodeEtDitQuellesFonctionsSontOuvertes() async throws {
        let e = try await client(FauxServeur(["GET /ia/etat": (200, etat)])).etatIa()
        XCTAssertTrue(AssistantIa.tacheOuverte(e, AssistantIa.tacheReformuler))
        XCTAssertFalse(AssistantIa.tacheOuverte(e, AssistantIa.tacheMessage))
        XCTAssertFalse(AssistantIa.tacheOuverte(e, AssistantIa.tacheQuestion))
        XCTAssertEqual(AssistantIa.resumeEtat(e), "L'assistant est actif. Les échanges ne sont pas conservés au-delà de 30 jours.")
        XCTAssertEqual(AssistantIa.resumeEtat(EtatIa()), "L'assistant n'est pas activé dans votre établissement.")
        var inactif = e; inactif.actif = false
        XCTAssertFalse(AssistantIa.tacheOuverte(inactif, AssistantIa.tacheReformuler))
        var sansModele = e; sansModele.modeleBranche = false
        XCTAssertTrue(AssistantIa.resumeEtat(sansModele).hasPrefix("Mode sans modèle"))
    }

    func testLeQuotaSeLitEnClair() {
        XCTAssertEqual(AssistantIa.libelleQuota(ConsommationIa(appelsAujourdhui: 3, quotaJour: 50, quotaRestant: 47)), "Il vous reste 47 demandes sur 50 aujourd'hui.")
        XCTAssertEqual(AssistantIa.libelleQuota(ConsommationIa(appelsAujourdhui: 49, quotaJour: 50, quotaRestant: 1)), "Il vous reste 1 demande sur 50 aujourd'hui.")
        XCTAssertEqual(AssistantIa.libelleQuota(ConsommationIa(appelsAujourdhui: 50, quotaJour: 50, quotaRestant: 0)), "Quota du jour atteint (50 demandes).")
        XCTAssertEqual(AssistantIa.libelleQuota(ConsommationIa()), "Aucune demande autorisée aujourd'hui.")
    }

    func testLaMentionNeManqueJamaisEtLeTexteEstBorne() {
        XCTAssertEqual(AssistantIa.mention(nil), AssistantIa.mentionParDefaut)
        XCTAssertEqual(AssistantIa.mention("  "), AssistantIa.mentionParDefaut)
        XCTAssertEqual(AssistantIa.mention("Mention du serveur"), "Mention du serveur")
        XCTAssertNil(AssistantIa.texteValide("   "))
        XCTAssertEqual(AssistantIa.texteValide("  bonjour \n"), "bonjour")
        XCTAssertNil(AssistantIa.texteValide(String(repeating: "a", count: AssistantIa.texteMax + 1)))
        XCTAssertNotNil(AssistantIa.texteValide(String(repeating: "a", count: AssistantIa.texteMax)))
        XCTAssertEqual(AssistantIa.compteur("hello"), "5 / 4000")
    }

    func testUneTacheEnvoieLeTexteTapeEtRienDAutre() async throws {
        let s = FauxServeur(["POST /ia/taches/texte.reformuler": (200, #"{"tache":"texte.reformuler","mode":"avec_modele","texte":"<b>Bonjour</b>","mention":"IA"}"#)])
        let r = try await client(s).lancerTacheIa("texte.reformuler", texte: "bjr", cle: "k1")
        XCTAssertEqual(String(data: s.recues[0].corps ?? Data(), encoding: .utf8), #"{"texte":"bjr"}"#)
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k1")
        // Le texte du modèle reste du texte : l'appli ne le transforme pas.
        XCTAssertEqual(r.texte, "<b>Bonjour</b>")
        XCTAssertEqual(AssistantIa.libelleMode(r), "Produit par une IA")
        XCTAssertEqual(AssistantIa.libelleMode(ReponseTacheIa(tache: "t", mode: "sans_modele", texte: "", mention: "")), "Réponse automatique, sans modèle")
    }

    func testLaQuestionAuxDocumentsNInventeRienSansSource() async throws {
        let s = FauxServeur(["POST /ia/documents/question": (200, #"{"reponse":null,"sources":[],"mention":"IA"}"#)])
        let r = try await client(s).questionDocumentIa("cantine ?")
        XCTAssertEqual(String(data: s.recues[0].corps ?? Data(), encoding: .utf8), #"{"question":"cantine ?"}"#)
        XCTAssertEqual(AssistantIa.resumeQuestion(r), "Je n'ai rien trouvé dans les documents de l'établissement.")
        let avec = ReponseDocumentIa(reponse: "Dix minutes.", sources: [SourceDocumentIa(id: "d1", titre: "Règlement")])
        XCTAssertEqual(AssistantIa.resumeQuestion(avec), "Dix minutes.")
        let sansTexte = ReponseDocumentIa(reponse: nil, sources: avec.sources)
        XCTAssertEqual(AssistantIa.resumeQuestion(sansTexte), "Documents trouvés (aucune réponse rédigée) :")
    }

    func testLesConversationsSeTriientSeLisentEtSEffacent() async throws {
        let s = FauxServeur([
            "GET /ia/conversations": (200, #"""
            [{"id":"c1","titre":"Ancienne","cree_le":"2026-12-01T09:00:00Z","maj_le":"2026-12-01T09:00:00Z","effacer_apres":"2027-01-01T09:00:00Z"},
             {"id":"c2","titre":"","eleve_id":"e1","cree_le":"2026-12-18T09:00:00Z","maj_le":"2026-12-18T10:00:00Z","effacer_apres":"2027-01-17T09:00:00Z"}]
            """#),
            "GET /ia/conversations/c2": (200, #"""
            {"conversation":{"id":"c2","titre":"","cree_le":"","maj_le":"","effacer_apres":""},
             "messages":[{"rang":2,"auteur":"assistant","contenu":"Voici","cree_le":""},{"rang":1,"auteur":"personne","contenu":"Aide","cree_le":""}],"mention":"IA"}
            """#),
            "DELETE /ia/conversations/c2": (204, ""),
        ])
        let c = client(s)
        let l = AssistantIa.conversationsTriees(try await c.conversationsIa())
        XCTAssertEqual(l.map(\.id), ["c2", "c1"])
        XCTAssertEqual(AssistantIa.titreConversation(l[0]), "Conversation sans titre")
        XCTAssertEqual(AssistantIa.detailConversation(l[0]), "mise à jour le 18/12/2026 · effacée le 17/01/2027 · sur un élève")
        let m = AssistantIa.messagesTries(try await c.conversationIa("c2").messages)
        XCTAssertEqual(m.map(AssistantIa.libelleAuteur), ["Vous", "Assistant (IA)"])
        try await c.effacerConversationIa("c2", cle: "k9")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k9")
        XCTAssertEqual(s.recues.last?.methode, "DELETE")
    }

    func testLaCarteDeBrouillonConfirmeSansCorpsEtRelitLesRefus() async throws {
        let s = FauxServeur([
            "GET /ia/brouillons/b1": (200, #"""
            {"id":"b1","commande_code":"message.envoyer","niveau":"N3","etat":"propose","apercu":"Envoi","expire_le":"2026-12-19T18:00:00Z",
             "elements":[{"rang":1,"apercu":"A","retenu":true},{"rang":2,"apercu":"B","retenu":false}],"mention":"IA"}
            """#),
            "POST /ia/brouillons/b1/confirmer": (200, #"{"issue":"refuse_reverification","nouvel_apercu":"Autre"}"#),
            "POST /ia/brouillons/b1/abandonner": (204, ""),
            "POST /ia/brouillons/b1/elements/2/retenir": (204, ""),
        ])
        let c = client(s)
        let b = try await c.brouillonIa("b1")
        XCTAssertTrue(AssistantIa.confirmable(b))
        var execute = b; execute.etat = "execute"
        XCTAssertFalse(AssistantIa.confirmable(execute))
        var aucun = b; aucun.elements = b.elements.map { ElementBrouillonIa(rang: $0.rang, apercu: $0.apercu, retenu: false) }
        XCTAssertFalse(AssistantIa.confirmable(aucun))
        XCTAssertEqual(AssistantIa.libelleEtatBrouillon(b), "À confirmer")
        XCTAssertEqual(AssistantIa.libelleNiveau(b.niveau), "Niveau 3 : confirmation renforcée")
        let issue = try await c.confirmerBrouillonIa("b1", cle: "k1")
        // Le serveur refuse tout paramètre sur la confirmation : aucun corps.
        XCTAssertNil(s.recues.last?.corps)
        XCTAssertTrue(AssistantIa.messageIssue(issue).contains("rien n'a été exécuté"))
        XCTAssertEqual(AssistantIa.messageIssue(IssueConfirmationIa(issue: "execute")), "Fait. L'action a été exécutée sous votre nom.")
        try await c.retenirElementIa("b1", rang: 2, retenu: true, cle: "k2")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"retenu":true}"#)
        try await c.abandonnerBrouillonIa("b1", cle: "k3")
        XCTAssertEqual(s.recues.dropFirst().map { $0.entetes["Idempotency-Key"] }, ["k1", "k2", "k3"])
    }

    func testPreparerUnMessageViseUnFilEtNEnvoieRien() async throws {
        let s = FauxServeur(["POST /ia/messages/preparer": (200, #"{"brouillon_id":"b7","apercu":"Réponse","mention":"IA"}"#)])
        let r = try await client(s).preparerMessageIa(filId: "f1", consigne: "Dites oui", cle: "k1")
        XCTAssertEqual(r.brouillonId, "b7")
        XCTAssertEqual(String(data: s.recues[0].corps ?? Data(), encoding: .utf8), #"{"consigne":"Dites oui","fil_id":"f1"}"#)
    }

    func testLaDemandeDeCarteEstCompleteOuDitCeQuiManque() {
        guard case .prete(let corps) = AbsenceAnnoncee.demande(eleve: "e1", appelant: "u1", debut: "2026-12-29", fin: "2026-12-29", moment: "matin", motif: "autre") else {
            return XCTFail("demande attendue")
        }
        XCTAssertEqual(corps.parametres.count, 6)
        guard case .manque = AbsenceAnnoncee.demande(eleve: "e1", appelant: "u1", debut: "2026-12-29", fin: "2026-12-30", moment: "matin", motif: "autre") else {
            return XCTFail("une demi-journée sur deux jours est refusée")
        }
        XCTAssertFalse(AbsenceAnnoncee.ouverte([]))
    }

    func testLAppelDicteNePointeQueCeQuiEstComplet() {
        let p = PropositionAppelIa(marques: [MarqueDicteeIa(eleveId: "1", nom: "A", etat: "absent"), MarqueDicteeIa(eleveId: "2", nom: "B", etat: "retard")], ambigus: ["C ou D"])
        XCTAssertEqual(AppelDicte.applicables(p).map(\.eleveId), ["1"])
        XCTAssertEqual(AppelDicte.reste(p).count, 1)
    }

    func testLAssistantSeMontreAuPersonnelAvecLeDroitSeulement() {
        let droit = [Droit(action: "ia.utiliser", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droit).contient(.assistantIa))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.assistantIa))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).contient(.assistantIa))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: droit).contient(.assistantIa))
        XCTAssertEqual(AssistantIa.prefixeChemins, "/ia/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let u = "00000000-0000-4000-8000-000000000001"
        try await ContratModule.verifier("assistant_ia", cas: [
            "etat": { _ = try await $0.etatIa() },
            "consommation": { _ = try await $0.consommationIa() },
            "tache": { _ = try await $0.lancerTacheIa("texte.reformuler", texte: "bjr") },
            "metiers": { _ = try await $0.metiersIa() },
            "metier_choix": { _ = try await $0.choixMetierIa("documents.pieces_manquantes", recherche: "pot") },
            "metier": { _ = try await $0.lancerMetierIa("documents.pieces_manquantes", DemandeMetierIaBody(cible: u)) },
            "question": { _ = try await $0.questionDocumentIa("règlement ?") },
            "message_preparer": { _ = try await $0.preparerMessageIa(filId: u, consigne: "oui") },
            "conversations": { _ = try await $0.conversationsIa() },
            "conversation": { _ = try await $0.conversationIa(u) },
            "brouillon": { _ = try await $0.brouillonIa(u) },
            "confirmation": { _ = try await $0.confirmerBrouillonIa(u) },
            "appel_dicte": { _ = try await $0.dicterAppelIa(appelId: u, texte: "Léo absent") },
            "declaration": { _ = try await $0.lireAbsenceIa("Léo sera absent demain matin") },
            "preparation": { _ = try await $0.preparerBrouillonIa(PreparerBrouillonIaBody(commande: AbsenceAnnoncee.commande, parametres: [])) },
        ])
    }
}
