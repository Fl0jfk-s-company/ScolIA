import XCTest
@testable import ScolIACore

/// Mes rendez-vous (socle 19, AG4), miroir de `MesRendezVousTest.kt`.
final class MesRendezVousTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    private func rdv(_ statut: String, hote: Bool = false, informe: Bool = false, debut: String? = nil) -> RdvIndividuel {
        let props = statut == "propose" ? [PropositionRdv(id: "p1", debut: "2027-01-12T13:00:00Z", fin: "2027-01-12T13:30:00Z")] : []
        return RdvIndividuel(id: "r1", eleveNom: nil, nature: "scolaire", restreint: false, hoteNom: nil, statut: statut,
                             motifCategorie: "resultats", modalite: "visio", salleLibelle: nil, lieuTexte: nil, debut: debut,
                             obligatoire: false, propositions: props, jeSuisHote: hote, informeSeulement: informe, motifDernierFait: nil)
    }

    func testBoutonsSelonLaPlace() {
        XCTAssertEqual(MesRendezVous.actions(rdv("propose")), [.choisir, .annuler])
        XCTAssertEqual(MesRendezVous.actions(rdv("demande", hote: true)), [.proposer, .refuser])
        XCTAssertEqual(MesRendezVous.actions(rdv("confirme", hote: true)), [.marquer, .annuler])
        XCTAssertEqual(MesRendezVous.actions(rdv("confirme")), [.empechement, .annuler])
        XCTAssertTrue(MesRendezVous.actions(rdv("annule")).isEmpty)
        XCTAssertTrue(MesRendezVous.actions(rdv("confirme", informe: true)).isEmpty)
    }

    func testHoraireDeParisEtTri() {
        XCTAssertTrue(MesRendezVous.horaire(rdv("confirme", debut: "2027-07-12T12:00:00Z")).hasSuffix("14h00"))
        XCTAssertEqual(MesRendezVous.horaire(rdv("confirme", informe: true, debut: "2027-07-12T12:00:00Z")), "")
        let tri = MesRendezVous.trier([rdv("annule"), rdv("confirme"), rdv("demande", hote: true)])
        XCTAssertEqual(tri.map(\.statut), ["demande", "confirme", "annule"])
    }

    func testMotifEtCreneaux() {
        XCTAssertNotNil(MesRendezVous.erreurMotif(rdv("confirme", hote: true), .annuler, " "))
        XCTAssertNil(MesRendezVous.erreurMotif(rdv("confirme"), .annuler, ""))
        let ligne = SaisieCreneauRdv(jour: "12/01/2027", debut: "14:00", fin: "14h30")
        XCTAssertEqual(MesRendezVous.creneaux([ligne, SaisieCreneauRdv()])?.creneaux,
                       [CreneauPropose(debut: "2027-01-12T13:00:00Z", fin: "2027-01-12T13:30:00Z")])
        XCTAssertNil(MesRendezVous.creneaux([SaisieCreneauRdv()]))
        XCTAssertNil(MesRendezVous.creneaux([SaisieCreneauRdv(jour: "12/01/2027", debut: "14:00", fin: "13:00")]))
        XCTAssertNil(MesRendezVous.creneaux([ligne, ligne]))
    }

    func testAppels() async throws {
        let liste = #"[{"id":"r1","eleve_id":"e","eleve_nom":"Léa Roy","nature":"scolaire","restreint":false,"hote_user_id":"h","hote_nom":"M. Sol","statut":"propose","initiative":"personnel","motif_categorie":"resultats","motif_detail":null,"modalite":"visio","salle_libelle":null,"lieu_texte":null,"debut":null,"fin":null,"obligatoire":false,"propositions":[{"id":"p1","debut":"2027-01-12T13:00:00Z","fin":"2027-01-12T13:30:00Z"}],"participants":[],"je_suis_hote":false,"informe_seulement":false,"motif_dernier_fait":null}]"#
        let s = FauxServeur([
            "GET /agenda/rdv": (200, liste),
            "GET /agenda/rdv/hotes?eleve_id=e": (200, #"[{"user_id":"h","nom":"M. Sol","role":"prof"}]"#),
            "POST /agenda/rdv/demandes": (200, "{}"),
            "POST /agenda/rdv/r1/choisir": (200, "{}"),
        ])
        let lus = try await client(s).mesRendezVous()
        XCTAssertTrue(MesRendezVous.attendMonChoix(lus[0]))
        let hotes = try await client(s).hotesRdv("e")
        XCTAssertEqual(MesRendezVous.libelleHote(hotes[0]), "M. Sol (professeur)")
        let demande = try XCTUnwrap(MesRendezVous.demande(eleveId: "e", hoteUserId: "h", motif: "autre", detail: " ",
                                                          modalite: "visio", accessibilite: false, interprete: true))
        try await client(s).demanderRdv(demande, cle: "k1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k1")
        try await client(s).choisirCreneauRdv("r1", propositionId: "p1")
        XCTAssertEqual(s.recues.last?.methode, "POST")
    }
}
