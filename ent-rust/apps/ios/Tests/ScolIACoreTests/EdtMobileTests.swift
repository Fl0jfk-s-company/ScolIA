import Foundation
import XCTest
@testable import ScolIACore

final class EdtMobileTests: XCTestCase {
    private func lire<T: Decodable>(_ json: String, _ type: T.Type) throws -> T {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        return try d.decode(T.self, from: Data(json.utf8))
    }

    private func seance(_ statut: String, remplacant: String? = nil) -> SeanceSemaine {
        SeanceSemaine(creneauId: "c1", jour: "2027-03-08", classe: "4B", matiereLibelle: "Maths", profUserId: "p", profNom: "M. A",
                      remplacantUserId: remplacant, remplacantNom: remplacant == nil ? nil : "Mme B", salle: "12",
                      heureDebut: "08:00:00", heureFin: "09:00:00", statut: statut, deplaceVers: nil, deplaceDepuis: nil)
    }

    func testSemaineLueEtJoursFermesInclus() throws {
        let s = try lire("""
        {"lundi":"2027-03-08","semaine_ab":"A","jours_fermes":[{"jour":"2027-03-10","libelle":"Férié"}],
         "seances":[{"creneau_id":"c1","jour":"2027-03-08","classe":"4B","classe_id":"k","groupe_id":null,
         "matiere_libelle":"Maths","prof_user_id":"u","prof_nom":null,"remplacant_user_id":null,"remplacant_nom":null,
         "salle":null,"heure_debut":"08:00:00","heure_fin":"09:00:00","statut":"annulee","deplace_vers":null,"deplace_depuis":null}]}
        """, SemaineEdt.self)
        XCTAssertEqual(EdtMobile.jours(s), ["2027-03-08", "2027-03-10"])
        XCTAssertEqual(EdtMobile.changement(s.seances[0], moi: "u"), "Annulé")
    }

    func testChangementsVisibles() {
        XCTAssertNil(EdtMobile.changement(seance("prevue"), moi: "u"))
        XCTAssertEqual(EdtMobile.changement(seance("remplacee", remplacant: "r"), moi: "u"), "Remplacé par Mme B")
        XCTAssertEqual(EdtMobile.changement(seance("remplacee", remplacant: "u"), moi: "u"), "Vous remplacez M. A")
        let salle = ChangementEdt(creneauId: "c1", jour: "2027-03-08", nature: "changement_salle", matiereLibelle: "", classe: "",
                                  heureDebut: "", heureFin: "", nouvelleSalle: "12", remplacantNom: nil, nouveauJour: nil,
                                  nouvelleHeureDebut: nil, nouvelleHeureFin: nil, motifPublic: nil)
        XCTAssertEqual(EdtMobile.changement(seance("prevue"), moi: "u", changements: [salle]), "Salle changée : 12")
    }

    func testCheminsEtLundi() {
        XCTAssertEqual(EdtMobile.cheminSemaine("2027-03-08"), "/edt/semaine?jour=2027-03-08")
        XCTAssertEqual(EdtMobile.cheminSemaine("2027-03-08", eleveId: "e1"), "/edt/semaine?cible=eleve&id=e1&jour=2027-03-08")
        XCTAssertEqual(EdtMobile.lundi("2027-03-14", decalage: 1), "2027-03-15")
    }

    func testDemainLu() throws {
        let t = try lire("""
        {"jour":"2027-03-09","intervenants_absents":[{"user_id":"u","nb_seances":3,"nb_sans_decision":2}],
         "seances_non_assurees":[{"seance_id":"s","jour":"2027-03-09","heure_debut":"08:00:00","heure_fin":"09:00:00","cours_id":null,"classe":"4B","raison":"cours_vacant"}],
         "remplacements_faits":1,"remplacements_a_faire":2,"salles_fermees":[{"salle_id":"l","nb_seances_a_deplacer":4}],
         "changements":{"annulees":2,"deplacees":0,"neutralisees":0,"modifiees":1,"ajoutees":0},
         "permanences":[{"heure_debut":"08:00:00","heure_fin":"09:00:00","effectif":24}],"notifications":{"envoyees":0,"a_envoyer":0}}
        """, TableauDemain.self)
        XCTAssertEqual(EdtMobile.resumeChangements(t.changements), "2 annulée(s), 1 modifiée(s)")
        XCTAssertEqual(t.sallesFermees[0].nbSeancesADeplacer, 4)
        XCTAssertEqual(t.permanences[0].effectif, 24)
    }

    func testDemandesGestesPermis() throws {
        func demande(_ etat: String) throws -> EdtDemande {
            try lire("""
            {"id":"d","nature":"echange","demandeur_user_id":"a","collegue_user_id":"b","etat":"\(etat)","auto":false}
            """, EdtDemande.self)
        }
        let collegue = try demande("en_attente_collegue")
        XCTAssertTrue(EdtMobile.aRepondre(collegue, moi: "b"))
        XCTAssertFalse(EdtMobile.aRepondre(collegue, moi: "a"))
        XCTAssertTrue(EdtMobile.annulable(collegue, moi: "a"))
        let attente = try demande("en_attente_adjoint")
        XCTAssertTrue(EdtMobile.decidable(attente, moi: "z"))
        XCTAssertFalse(EdtMobile.decidable(attente, moi: "a"))
        XCTAssertFalse(EdtMobile.decisionValide(accepte: false, motif: " "))
        XCTAssertTrue(EdtMobile.decisionValide(accepte: true, motif: ""))
    }
}
