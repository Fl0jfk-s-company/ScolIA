import XCTest
@testable import ScolIACore

/// Agenda (socle 19), cahier « à faire » (socle 20), changements d'emploi du temps (socle 10), miroir de `AgendaTest.kt`.
final class AgendaTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let vue = """
    {"du":"2026-12-07","au":"2026-12-20","champ_futur":1,"sources_indisponibles":[{"source":"sorties","raison":"lecture impossible"}],"elements":[
      {"source":"evenements","id":"ev1","titre":"Réunion parents","debut":"2026-12-08T17:00:00Z","fin":"2026-12-08T18:00:00Z","jour":"2026-12-08","jour_fin":"2026-12-08",
       "heure_debut":"18:00:00","heure_fin":"19:00:00","journee_entiere":false,"lieu":"Salle 12","statut":"publie","nature":"reunion_parents","role":"invite","reponse":"en_attente","eleve_id":null},
      {"source":"evenements","id":"ev2","titre":"Journée banalisée","debut":"2026-12-08T00:00:00Z","fin":"2026-12-09T00:00:00Z","jour":"2026-12-08","jour_fin":"2026-12-09",
       "heure_debut":null,"heure_fin":null,"journee_entiere":true,"lieu":null,"statut":"annule","nature":"journee_banalisee","role":"lecteur","reponse":null,"eleve_id":null},
      {"source":"rendez_vous","id":"rv1","titre":"Rendez-vous avec le professeur principal","debut":"2026-12-07T15:30:00Z","fin":"2026-12-07T15:50:00Z","jour":"2026-12-07","jour_fin":"2026-12-07",
       "heure_debut":"16:30:00","heure_fin":"16:50:00","journee_entiere":false,"lieu":null,"statut":"confirme","nature":"rendez_vous","role":"famille","reponse":null,"eleve_id":"e1"}]}
    """

    let detail = """
    {"id":"ev1","type_code":"reunion_parents","titre":"Réunion parents","description":"Bilan du trimestre","debut":"2026-12-08T17:00:00Z","fin":"2026-12-08T18:00:00Z",
      "jour":"2026-12-08","jour_fin":"2026-12-08","heure_debut":"18:00:00","heure_fin":"19:00:00","journee_entiere":false,"lieu":"Salle 12","confidentialite":"participants",
      "statut":"publie","motif_annulation":null,"serie_id":null,"occurrence_detachee":false,"version":1,"organisateur_user_id":"u9","organisateur_nom":"Mme Durand",
      "je_suis_organisateur":false,"ma_reponse":"oui","participants":null,"nb_oui":3,"nb_non":1,"nb_peut_etre":0,"nb_en_attente":4,
      "coupon":{"question":"Quel créneau ?","choix":["18 h","19 h"],"decompte":null,"mon_choix":2}}
    """

    func testDecodeLaVueEtClasseParJour() async throws {
        let s = FauxServeur(["GET /agenda?du=2026-12-07&au=2026-12-20&sources=evenements,rendez_vous,edt,calendrier,semaine_etablissement&eleve_id=e1": (200, vue)])
        let v = try await client(s).agenda(du: "2026-12-07", au: "2026-12-20", eleveId: "e1")
        XCTAssertEqual(v.elements.count, 3)
        let jours = AgendaMobile.parJour(v)
        XCTAssertEqual(jours.map(\.jour), ["2026-12-07", "2026-12-08"])
        // Une journée entière passe avant les heures.
        XCTAssertEqual(jours[1].elements.map(\.titre), ["Journée banalisée", "Réunion parents"])
        XCTAssertEqual(AgendaMobile.sourcesAbsentes(v), "Non disponible pour le moment : Sortie.")
    }

    func testLignesHorairesEtOuverture() throws {
        let v = try ApiClient.decodeur.decode(VueAgenda.self, from: Data(vue.utf8))
        let reunion = v.elements[0]
        XCTAssertEqual(AgendaMobile.horaire(reunion), "18:00–19:00")
        XCTAssertEqual(AgendaMobile.detailLigne(reunion), "18:00–19:00 · Salle 12 · Réponse attendue")
        XCTAssertEqual(AgendaMobile.detailLigne(v.elements[1]), "Du 08/12 au 09/12 · Annulé")
        XCTAssertTrue(AgendaMobile.ouvrable(reunion))
        XCTAssertFalse(AgendaMobile.ouvrable(v.elements[2]), "un rendez-vous n'a pas de détail d'événement")
        XCTAssertEqual(AgendaMobile.libelleNature("rendez_vous"), "Rendez-vous")
        XCTAssertEqual(AgendaMobile.titreJour("2026-12-08"), "mardi 8 déc.")
        XCTAssertEqual(AgendaMobile.titreJour("2026-12-06"), "dimanche 6 déc.")
        XCTAssertEqual(AgendaMobile.titreJour("pas une date"), "pas une date")
        XCTAssertEqual(AgendaMobile.titreJour("2026-02-31"), "2026-02-31")
        let p = try XCTUnwrap(AgendaMobile.plage(depuis: "2026-12-07"))
        XCTAssertEqual(p.du, "2026-12-07")
        XCTAssertEqual(p.au, "2026-12-20")
        XCTAssertNil(AgendaMobile.plage(depuis: "demain"))
    }

    func testRepondALInvitationAvecLaCleDeLIntention() async throws {
        let s = FauxServeur([
            "GET /agenda/evenements/ev1": (200, detail),
            "POST /agenda/evenements/ev1/reponse": (200, detail),
            "POST /agenda/evenements/ev1/coupon": (200, detail),
        ])
        let c = client(s)
        let e = try await c.evenementAgenda("ev1")
        XCTAssertTrue(AgendaMobile.peutRepondre(e))
        XCTAssertEqual(e.maReponse, "oui")
        XCTAssertEqual(e.coupon?.monChoix, 2)
        XCTAssertEqual(e.organisateurNom, "Mme Durand")
        _ = try await c.repondreInvitation("ev1", .peutEtre, cle: "k1")
        _ = try await c.repondreCoupon("ev1", choix: 1, cle: "k2")
        let rep = try XCTUnwrap(s.recues.first { $0.url.absoluteString.hasSuffix("/reponse") })
        XCTAssertEqual(String(decoding: rep.corps ?? Data(), as: UTF8.self), #"{"reponse":"peut_etre"}"#)
        XCTAssertEqual(rep.entetes["Idempotency-Key"], "k1")
        let cou = try XCTUnwrap(s.recues.first { $0.url.absoluteString.hasSuffix("/coupon") })
        XCTAssertEqual(String(decoding: cou.corps ?? Data(), as: UTF8.self), #"{"choix":1}"#)
        XCTAssertEqual(cou.entetes["Idempotency-Key"], "k2")
        XCTAssertEqual(AgendaMobile.intentionReponse("ev1", .peutEtre), "agenda-reponse:ev1:peut_etre")
    }

    func testLOrganisateurEtLEvenementAnnuleNeRepondentPas() throws {
        let organisateur = detail.replacingOccurrences(of: #""je_suis_organisateur":false"#, with: #""je_suis_organisateur":true"#)
        let annule = detail.replacingOccurrences(of: #""statut":"publie""#, with: #""statut":"annule""#)
        XCTAssertFalse(AgendaMobile.peutRepondre(try ApiClient.decodeur.decode(EvenementAgenda.self, from: Data(organisateur.utf8))))
        XCTAssertFalse(AgendaMobile.peutRepondre(try ApiClient.decodeur.decode(EvenementAgenda.self, from: Data(annule.utf8))))
        let nonInvite = detail.replacingOccurrences(of: #""ma_reponse":"oui""#, with: #""ma_reponse":null"#)
        XCTAssertFalse(AgendaMobile.peutRepondre(try ApiClient.decodeur.decode(EvenementAgenda.self, from: Data(nonInvite.utf8))), "non invité : le serveur répondrait 404")
    }

    let travaux = """
    [{"travail":{"id":"t1","seance_id":null,"classe_id":"c1","groupe_id":null,"cible":"4B","matiere_libelle":"Maths","auteur":"M. Petit","type_travail":"a_faire",
        "titre":"Exercices 3 et 4","consigne":"p. 52","donne_le":"2026-12-03","pour_le":"2026-12-09","duree_estimee_min":75,"rendu_en_ligne":false,"date_limite":null,
        "acceptation_retard":false,"formats_acceptes":[],"version":1,"pieces":[]},"fait":false,"vu":true,"remise":null},
      {"travail":{"id":"t2","matiere_libelle":"Histoire","auteur":"Mme Roux","type_travail":"a_rendre","titre":"Exposé","consigne":"","donne_le":"2026-12-01","pour_le":"2026-12-08",
        "duree_estimee_min":null,"rendu_en_ligne":true,"cible":"4B","version":2,"pieces":[]},"fait":true,"vu":true,"remise":{"id":"r1","statut":"rendu","en_retard":true}}]
    """

    func testTravauxAFaireEtMarquageFait() async throws {
        let s = FauxServeur([
            "GET /cahier/agenda?du=2026-12-07&au=2026-12-20": (200, travaux),
            "PUT /cahier/travaux/t1/fait": (204, ""),
        ])
        let c = client(s)
        let l = AgendaMobile.trier(try await c.travauxAFaire(du: "2026-12-07", au: "2026-12-20"))
        XCTAssertEqual(l.map(\.travail.id), ["t1", "t2"], "non faits d'abord")
        XCTAssertEqual(AgendaMobile.detailTravail(l[0]), "1 h 15 · M. Petit")
        XCTAssertEqual(AgendaMobile.detailTravail(l[1]), "À rendre · Mme Roux · Rendu en retard")
        XCTAssertFalse(AgendaMobile.remiseSurLeWeb(l[1]), "déjà rendu")
        try await c.marquerTravailFait("t1", fait: true, cle: "k3")
        let r = try XCTUnwrap(s.recues.first { $0.methode == "PUT" })
        XCTAssertEqual(String(decoding: r.corps ?? Data(), as: UTF8.self), #"{"fait":true}"#)
        XCTAssertEqual(r.entetes["Idempotency-Key"], "k3")
        XCTAssertEqual(AgendaMobile.intentionFait("t1", true), "cahier-fait:t1:true")
    }

    func testChangementsDEdt() async throws {
        let s = FauxServeur(["GET /eleves/e1/edt/changements?du=2026-12-07&au=2026-12-20": (200, """
        [{"creneau_id":"c1","jour":"2026-12-09","nature":"remplacement","matiere_libelle":"Maths","classe":"4B","heure_debut":"08:00:00","heure_fin":"09:00:00","nouvelle_salle":null,
          "remplacant_nom":"M. Lenoir","nouveau_jour":null,"nouvelle_heure_debut":null,"nouvelle_heure_fin":null,"motif_public":null,"enregistre_le":"2026-12-06T10:00:00Z"},
         {"creneau_id":"c2","jour":"2026-12-08","nature":"deplacement","matiere_libelle":"SVT","classe":"4B","heure_debut":"10:00:00","heure_fin":"11:00:00","nouvelle_salle":null,
          "remplacant_nom":null,"nouveau_jour":"2026-12-11","nouvelle_heure_debut":"14:00:00","nouvelle_heure_fin":"15:00:00","motif_public":"Sortie","enregistre_le":"2026-12-06T10:00:00Z"},
         {"creneau_id":"c3","jour":"2026-12-01","nature":"annulation","matiere_libelle":"EPS","classe":"4B","heure_debut":"15:00:00","heure_fin":"16:00:00","enregistre_le":"2026-11-30T10:00:00Z"}]
        """)])
        let l = try await client(s).changementsEdt(eleveId: "e1", du: "2026-12-07", au: "2026-12-20")
        let avenir = AgendaMobile.changementsAVenir(l, aujourdhui: "2026-12-07")
        XCTAssertEqual(avenir.map(\.creneauId), ["c2", "c1"])
        XCTAssertEqual(AgendaMobile.libelleChangement(avenir[0]), "Cours déplacé au vendredi 11 déc. à 14:00")
        XCTAssertEqual(AgendaMobile.detailChangement(avenir[0]), "10:00–11:00 · SVT · Sortie")
        XCTAssertEqual(AgendaMobile.libelleChangement(avenir[1]), "Cours remplacé par M. Lenoir")
        XCTAssertEqual(AgendaMobile.libelleChangement(l[2]), "Cours annulé")
        XCTAssertNil(l[2].remplacantNom)
    }
}
