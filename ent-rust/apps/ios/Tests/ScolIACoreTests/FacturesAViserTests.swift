import XCTest
@testable import ScolIACore

/// Factures fournisseurs à viser, mobile (socle 48, CG-M1) : miroir de `FacturesAViserTest.kt`.
final class FacturesAViserTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    let liste = #"[{"annulee_motif":null,"bap_1_le":null,"bap_1_par_user_id":null,"bap_2_le":null,"bap_2_par_user_id":null,"blocage_detail":null,"blocage_motif":null,"commande_id":"00000000-0000-4000-8000-000000000104","contrat_id":null,"date_echeance":"2027-01-31","date_facture":"2026-12-15","depose_le":"2026-12-15T09:00:00Z","depose_par_user_id":"00000000-0000-4000-8000-000000000102","ecriture_id":null,"etat":"rapprochee","facture_origine_id":null,"fournisseur_id":"00000000-0000-4000-8000-000000000105","fournisseur_nom":"Papeterie du centre","fournisseur_numero":"F-0001","iban_imprime_masque":null,"id":"00000000-0000-4000-8000-000000000106","nature":"facture","niveau_bap":"comptable","numero":"FF-2026-0012","piece_reference":null,"reference_fournisseur":"F-9981","total_ht_centimes":12504,"total_ttc_centimes":15005,"total_tva_centimes":2501}]"#
    let detail = #"{"decisions":[],"facture":{"annulee_motif":null,"bap_1_le":null,"bap_1_par_user_id":null,"bap_2_le":null,"bap_2_par_user_id":null,"blocage_detail":null,"blocage_motif":null,"commande_id":"00000000-0000-4000-8000-000000000104","contrat_id":null,"date_echeance":"2027-01-31","date_facture":"2026-12-15","depose_le":"2026-12-15T09:00:00Z","depose_par_user_id":"00000000-0000-4000-8000-000000000102","ecriture_id":null,"etat":"rapprochee","facture_origine_id":null,"fournisseur_id":"00000000-0000-4000-8000-000000000105","fournisseur_nom":"Papeterie du centre","fournisseur_numero":"F-0001","iban_imprime_masque":null,"id":"00000000-0000-4000-8000-000000000106","nature":"facture","niveau_bap":"comptable","numero":"FF-2026-0012","piece_reference":null,"reference_fournisseur":"F-9981","total_ht_centimes":12504,"total_ttc_centimes":15005,"total_tva_centimes":2501},"lignes":[{"commande_ligne_id":null,"compte_numero":"606400","designation":"Ramettes de papier","id":"00000000-0000-4000-8000-000000000107","ordre":1,"prix_unitaire_ht_centimes":1250,"quantite":10,"total_ht_centimes":12500,"total_tva_centimes":2500,"tva_bp":2000}],"litiges":[],"rapprochement":{"accepte_le":null,"accepte_motif":null,"accepte_par_user_id":null,"calcule_le":"2026-12-15T09:01:00Z","dans_tolerance":true,"ecart_prix_centimes":4,"lignes_hors_commande":0,"lignes_non_recues":0,"resultat":"ecart","tolerance_centimes":50}}"#

    func testLeVisaEnvoieLeBonAPayerEtLeLitigeSonMotif() async throws {
        let s = FauxServeur([
            "GET /comptabilite/achats/factures?etat=rapprochee": (200, liste),
            "GET /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106": (200, detail),
            "POST /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106/bon-a-payer": (200, detail.replacingOccurrences(of: "\"rapprochee\"", with: "\"bon_a_payer\"")),
            "POST /comptabilite/achats/factures/00000000-0000-4000-8000-000000000106/litige": (200, detail.replacingOccurrences(of: "\"rapprochee\"", with: "\"litige\"")),
        ])
        let c = client(s)
        let f = try await c.facturesAViser("rapprochee")[0]
        XCTAssertTrue(FacturesAViser.visable(f))
        XCTAssertEqual(FacturesAViser.libelleVisa(f), "Bon à payer")
        let d = try await c.detailFactureAViser(f.id)
        XCTAssertEqual(d.lignes.count, 1)
        XCTAssertEqual(FacturesAViser.libelleRapprochement(try XCTUnwrap(d.rapprochement)), "Écart de 0,04 € avec la commande (dans la tolérance)")
        let b = try await c.bonAPayerFacture(f.id, cle: "k1")
        XCTAssertEqual(b.facture.etat, "bon_a_payer")
        let l = try await c.ouvrirLitigeFacture(f.id, motif: try XCTUnwrap(FacturesAViser.litige(" prix non conforme ")), cle: "k2")
        XCTAssertEqual(l.facture.etat, "litige")
        XCTAssertTrue(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8)?.contains(#""motif":"prix non conforme""#) == true)
    }

    func testLesReglesDEcranRestentSimples() {
        XCTAssertNil(FacturesAViser.litige("  ab "))
        XCTAssertEqual(FacturesAViser.litige(String(repeating: "x", count: 900))?.count, 500)
        let f = FactureAViser(id: "1", numero: "FF-1", nature: "avoir", fournisseurNom: "F", totalTtcCentimes: 1250, etat: "bon_a_payer_1")
        XCTAssertEqual(FacturesAViser.montant(f), "-12,50 €")
        XCTAssertEqual(FacturesAViser.libelleVisa(f), "Visa de la direction : bon à payer")
        XCTAssertFalse(FacturesAViser.visable(FactureAViser(id: "2", numero: "FF-2", etat: "payee")))
        XCTAssertEqual(FacturesAViser.jour("2026-12-15"), "15/12/2026")
    }

    func testLesFacturesSeMontrentSelonLesDroits() {
        XCTAssertTrue(Capacites.espace(me: me("compta"), droits: [Droit(action: "factures_fournisseurs.valider", portee: "etablissement")]).contient(.facturesAViser))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "budget.voter", portee: "etablissement")]).contient(.facturesAViser))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "achats.receptionner", portee: "etablissement")]).contient(.facturesAViser))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.facturesAViser))
        XCTAssertEqual(FacturesAViser.prefixeChemins, "/comptabilite/achats/factures")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("factures_a_viser", cas: [
            "factures": { _ = try await $0.facturesAViser("rapprochee") },
            "detail_facture": { _ = try await $0.detailFactureAViser("f1") },
            "bon_a_payer": { _ = try await $0.bonAPayerFacture("f1") },
            "litige": { _ = try await $0.ouvrirLitigeFacture("f1", motif: "motif") },
        ])
    }
}
