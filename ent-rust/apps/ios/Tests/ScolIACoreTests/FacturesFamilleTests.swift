import XCTest
@testable import ScolIACore

/// Mes factures, côté famille (socle 24, lecture seule), miroir de `FacturesFamilleTest.kt`.
final class FacturesFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let espace = #"""
    {"comptes":[{"foyer_id":"f1","foyer":"Famille Durand","mode_paiement":"prelevement","solde_centimes":123450,"credit_centimes":0,
      "factures":[
        {"id":"a","numero":"F-2026-0002","type_piece":"facture","statut":"emise","libelle":"Scolarité T2","total_centimes":150000,"regle_centimes":26550,"reste_centimes":123450},
        {"id":"b","numero":"F-2026-0003","type_piece":"facture","statut":"brouillon","libelle":"Brouillon","total_centimes":100,"regle_centimes":0,"reste_centimes":100},
        {"id":"c","numero":"F-2026-0001","type_piece":"avoir","statut":"emise","libelle":"Avoir cantine","total_centimes":5000,"regle_centimes":0,"reste_centimes":0}],
      "echeances":[
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e2","rang":2,"libelle":"Échéance 2","date_echeance":"2026-03-05","montant_centimes":75000,"couvert_centimes":0,"etat":"a_venir","prelevement":"prevu"}},
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e1","rang":1,"libelle":"Échéance 1","date_echeance":"2026-02-05","montant_centimes":75000,"couvert_centimes":26550,"etat":"en_retard","prelevement":null}},
        {"facture_id":"a","facture_numero":"F-2026-0002","echeance":{"id":"e0","rang":0,"libelle":"Acompte","date_echeance":"2026-01-05","montant_centimes":10000,"couvert_centimes":10000,"etat":"payee","prelevement":"execute"}}],
      "mandats":[{"id":"m","rum":"RUM1","iban_masque":"FR76 **** 1234","titulaire":"M. Durand","statut":"actif"}]}],
      "paiement_en_ligne":null}
    """#

    func testMontantsEtDates() {
        XCTAssertEqual(FacturesFamille.euros(123450), "1 234,50 €")
        XCTAssertEqual(FacturesFamille.euros(5), "0,05 €")
        XCTAssertEqual(FacturesFamille.euros(-1200), "-12,00 €")
        XCTAssertEqual(FacturesFamille.date("2026-03-05"), "05/03/2026")
    }

    func testLectureDuCompte() async throws {
        let s = FauxServeur(["GET /finances/famille": (200, espace)])
        let espaceLu = try await client(s).financesFamille()
        let c = try XCTUnwrap(espaceLu.comptes?.first)
        XCTAssertEqual(FacturesFamille.solde(c), "Reste à payer : 1 234,50 €")
        let f = c.factures ?? []
        XCTAssertEqual(FacturesFamille.visibles(f).map(\.numero), ["F-2026-0002", "F-2026-0001"])
        XCTAssertEqual(FacturesFamille.detailFacture(f[0]), "À régler · reste 1 234,50 € sur 1 500,00 €")
        XCTAssertEqual(FacturesFamille.detailFacture(f[2]), "Avoir émis · 50,00 €")
        let p = FacturesFamille.prochaines(c)
        XCTAssertEqual(p.map { $0.echeance.libelle }, ["Échéance 1", "Échéance 2"])
        XCTAssertEqual(FacturesFamille.detailEcheance(p[0]), "En retard · 484,50 € à régler")
        XCTAssertEqual(FacturesFamille.detailEcheance(p[1]), "À venir · 750,00 € à régler · Prélèvement prévu")
    }

    func testCompteAJourEtCredit() {
        XCTAssertEqual(FacturesFamille.solde(CompteFamille()), "Compte à jour")
        XCTAssertEqual(FacturesFamille.solde(CompteFamille(creditCentimes: 2000)), "Crédit en votre faveur : 20,00 €")
    }

    func testRecusDePaiementEtAnneesScolaires() {
        let c = CompteFamille(foyerId: "f1", factures: [
            FactureFamille(id: "a", anneeScolaire: "2026-2027"),
            FactureFamille(id: "b", statut: "brouillon", anneeScolaire: "2027-2028"),
            FactureFamille(id: "c", anneeScolaire: "2025-2026"),
            FactureFamille(id: "d", anneeScolaire: "n'importe quoi"),
        ])
        XCTAssertEqual(FacturesFamille.anneesProposees(c), ["2026-2027", "2025-2026"])
        XCTAssertEqual(FacturesFamille.periode("2026-2027")?.du, "2026-09-01")
        XCTAssertEqual(FacturesFamille.periode("2026-2027")?.au, "2027-08-31")
        XCTAssertNil(FacturesFamille.periode("2026-2028"))
        XCTAssertEqual(FacturesFamille.libelleMoyen("cheque"), "Chèque")
        XCTAssertEqual(FacturesFamille.libelleMoyen(nil), "Autre moyen")
    }

    func testLecturePaiements() async throws {
        let chemin = FacturesFamille.cheminPaiements(foyerId: "f1", du: "2026-09-01", au: "2027-08-31")
        let corps = #"""
        {"foyer_id":"f1","foyer":"Famille Durand","du":"2026-09-01","au":"2027-08-31","total_centimes":30000,
         "paiements":[{"id":"p1","date":"2026-10-03","facture_numero":"F-2026-0002","libelle":"Scolarité T1","moyen":"cheque","montant_centimes":30000}]}
        """#
        let s = FauxServeur(["GET \(chemin)": (200, corps)])
        let p = try await client(s).paiementsFamille(foyerId: "f1", annee: "2026-2027")
        XCTAssertEqual(p.totalCentimes, 30000)
        XCTAssertEqual(FacturesFamille.detailPaiement(p.paiements![0]), "Chèque · Scolarité T1")
    }
}
