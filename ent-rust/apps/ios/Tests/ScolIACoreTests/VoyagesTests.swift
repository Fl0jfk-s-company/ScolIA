import XCTest
@testable import ScolIACore

/// Voyages (socle 42), miroir de `VoyagesTest.kt`.
final class VoyagesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func testLesVoyagesDeLaFamilleDecodent() async throws {
        let s = FauxServeur(["GET /voyages/famille": (200, """
        [{"sortie_id":"s1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","destination":"GB","destination_libelle":"Londres",
          "point_rendez_vous":"Parking du lycée","etat":"ouverte","enfant_prenom":"Léa","etat_participant":"bloque","champ_futur":1}]
        """)])
        let v = try await client(s).sortiesFamille()[0]
        XCTAssertEqual(Voyages.lieu(v.destination, v.destinationLibelle), "Londres")
        XCTAssertEqual(Voyages.periode(v.debut, v.fin), "du 10/03/2027 au 14/03/2027")
        XCTAssertEqual(Voyages.jourHeure(v.debut), "10/03/2027 à 6 h")
        XCTAssertEqual(Voyages.libelleEtat(v.etat), "Inscriptions ouvertes")
    }

    func testMaPartEtMesVersementsDecodentEtSeLisent() async throws {
        let s = FauxServeur(["GET /voyages/s1/argent/mes-versements": (200, """
        [{"participant_id":"p1","eleve_prenom":"Léa","compte_id":"c1","payeur":"Dupont","part_centimes":150050,"verse_centimes":50000,"aides_centimes":10000,"reste_centimes":90050,"etat":"en_cours",
          "echeances":[{"date":"2027-01-15","centimes":50000},{"date":"2027-02-15","centimes":40050}],
          "versements":[{"id":"v1","sens":"entrant","moyen":"virement","montant_centimes":50000,"date_valeur":"2026-12-01"}],"reports":[]}]
        """)])
        let p = try await client(s).partVoyage("s1")[0]
        XCTAssertEqual(Voyages.euros(p.partCentimes), "1 500,50 €")
        XCTAssertEqual(Voyages.libelleReste(p), "Reste 900,50 €")
        XCTAssertEqual(Voyages.prochaineEcheance(p, aujourdhui: "2027-01-16")?.date, "2027-02-15")
        XCTAssertEqual(Voyages.resteAPayer(p), 90050)
        let solde = MaPartVoyage(elevePrenom: "Léa", partCentimes: 150050, resteCentimes: 0)
        XCTAssertEqual(Voyages.libelleReste(solde), "Soldé")
        XCTAssertNil(Voyages.prochaineEcheance(solde, aujourdhui: "2026-12-05"))
        XCTAssertEqual(Voyages.libelleReste(MaPartVoyage(elevePrenom: "Léa", partCentimes: 0, resteCentimes: 0)), "Aucun montant dû")
        XCTAssertEqual(Voyages.euros(-1205), "-12,05 €")
    }

    func testLeJournalDeFamilleMontreLeTexteEtLesPhotos() async throws {
        let s = FauxServeur(["GET /voyages/journal-famille": (200, """
        [{"sortie_id":"s1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","auteur":"L'équipe du voyage",
          "publications":[{"id":"j1","type":"point","nature_point":"arrivee","texte":"Bien arrivés.","publiee_le":"2027-03-10T15:00:00Z",
                           "photos":[{"id":"ph1","nom":"a.jpg","taille":1200},{"id":"ph2","nom":"b.jpg","taille":900}]},
                          {"id":"j2","type":"texte","texte":"Visite du musée.","publiee_le":"2027-03-11T10:00:00Z","photos":[]}]}]
        """)])
        let j = try await client(s).journalVoyagesFamille()[0]
        XCTAssertEqual(j.auteur, "L'équipe du voyage")
        XCTAssertEqual(j.publications[0].photos.map(\.id), ["ph1", "ph2"])
        XCTAssertNil(j.publications[0].retiree)
        XCTAssertNil(VoyagesGestes.libelleMasquees(j.publications[0]))
    }

    func testLaListeEtLeDetailD_unEncadrant() async throws {
        let s = FauxServeur([
            "GET /voyages?mes=true&a_venir=true": (200, """
            [{"id":"s2","reference":"V-2","titre":"Rome","debut":"2027-04-01T06:00:00Z","fin":"2027-04-05T18:00:00Z","destination":"IT","destination_libelle":null,"nature":"voyage","forme":"x","etat":"prete","serie_id":null,
              "porteur_nom":"Marie Martin","nb_inscrits":28,"acces_detail":true,"est_porteur":false},
             {"id":"s1","reference":"V-1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","destination":"GB","nature":"voyage","etat":"ouverte","acces_detail":true,"est_porteur":true}]
            """),
            "GET /voyages/s1": (200, """
            {"sortie":{"id":"s1","annee_id":"a","reference":"V-1","titre":"Londres","objectifs":"Langue","destination":"GB","destination_libelle":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z",
                       "etat":"ouverte","point_rendez_vous":"Parking","consignes_transport":"Valise cabine","version":3,"places":30},
             "porteur_nom":"Paul Durand","publics":[],"etapes":[],"encadrants":[{"id":"e1","agent_id":"g1","nom":"Martin","prenom":"Marie","role":"accompagnateur"}],
             "nb_inscrits":28,"nb_desistes":1,"prochaine_etape":{},"audit":[],"acces":{"porteur":true,"encadrant":false,"detail":true,"modifier":true},"commandes":[]}
            """),
        ])
        let c = client(s)
        let l = Voyages.mesVoyagesDabord(try await c.voyagesAVenir())
        XCTAssertEqual(l.map(\.id), ["s1", "s2"], "celui que je porte d'abord")
        let d = try await c.detailVoyage("s1")
        XCTAssertEqual(d.sortie.pointRendezVous, "Parking")
        XCTAssertEqual(Voyages.libelleRoleEncadrant(d.encadrants[0].role), "Accompagnateur")
        XCTAssertEqual(d.nbInscrits, 28)
    }

    func testLesVoyagesSeMontrentAuxFamillesEtAuPersonnelAutorise() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.maPartVoyage))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.maPartVoyage))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "voyages.annuaire", portee: "etablissement")]).contient(.voyages))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.voyages))
        XCTAssertEqual(Voyages.prefixeChemins, "/voyages/")
    }
}
