import XCTest
@testable import ScolIACore

/// Prélèvements SEPA de la famille (socle 25, P2 et P3a), miroir de `PrelevementsTest.kt`.
final class PrelevementsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let mandatsJson = """
    [{"id":"m1","foyer_id":"f1","rum":"FR12ZZZ-27-1","statut":"en_attente_signature","origine":"electronique","version":1,"iban_masque":"FR76 •••• 0189","titulaire":"E. Dupont","avenant_en_attente":false,"ne_sert_plus":false,"a_resigner":false,"preuve_disponible":false,"champ_futur":1},
     {"id":"m2","rum":"FR12ZZZ-26-4","statut":"actif","origine":"papier","version":2,"iban_masque":"FR14 •••• 2606","titulaire":"E. Dupont","avenant_en_attente":true},
     {"id":"m3","rum":"X","statut":"revoke","origine":"historique","iban_masque":"FR14 •••• 0000","titulaire":"Z"}]
    """

    let annoncesJson = """
    [{"id":"p1","foyer_id":"f1","foyer":"Famille Dupont","rum":"FR12ZZZ-26-4","nature":"specifique","delai_jours":14,
      "echeances":[{"echeance_id":"x","facture_numero":"F-2027-014","libelle":"Scolarité","montant_centimes":40000,"date_prevue":"2027-04-05"},
                   {"echeance_id":"y","facture_numero":"F-2027-014","libelle":"Cantine","montant_centimes":12345,"date_prevue":"2027-04-05"}],
      "remise_prouvee_le":"2027-02-10T10:00:00Z","annulee_le":null,"statut":"remise_prouvee"},
     {"id":"p2","foyer":"Famille Dupont","rum":"R","nature":"annuelle","echeances":[],"annulee_le":"2027-02-11T10:00:00Z","statut":"annulee"}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.prelevements))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.prelevements))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "facturation.gerer", portee: "etablissement")]).contient(.prelevements))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeMandatsEtRegles() async throws {
        let s = FauxServeur(["GET /paiements/mandats": (200, mandatsJson)])
        let l = try await client(s).mesMandats()
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(l[0].ibanMasque, "FR76 •••• 0189")
        XCTAssertTrue(Prelevements.asigner(l[0]))
        XCTAssertTrue(Prelevements.asigner(l[1]), "un avenant attend la signature")
        XCTAssertFalse(Prelevements.asigner(l[2]))
        XCTAssertEqual(Prelevements.aSigner(l), 2)
        XCTAssertEqual(Prelevements.vivants(l).map(\.id), ["m1", "m2"])
        XCTAssertEqual(Prelevements.libelleStatut(l[0].statut), "À signer")
        XCTAssertEqual(Prelevements.libelleStatut("?"), "Inconnu")
        XCTAssertEqual(Prelevements.libelleOrigine("papier"), "mandat papier")
    }

    func testDecodeAnnoncesEtMontants() async throws {
        let s = FauxServeur(["GET /paiements/prenotifications": (200, annoncesJson)])
        let l = try await client(s).mesPrenotifications()
        XCTAssertEqual(Prelevements.actives(l).map(\.id), ["p1"])
        XCTAssertEqual(Prelevements.total(l[0]), 52_345)
        XCTAssertEqual(Prelevements.euros(52_345), "523,45\u{00A0}€")
        XCTAssertEqual(Prelevements.euros(123_456), "1\u{202F}234,56\u{00A0}€")
        XCTAssertEqual(Prelevements.euros(-5), "-0,05\u{00A0}€")
        XCTAssertEqual(Prelevements.ligne(l[0].echeances[0]), "F-2027-014 — Scolarité : 400,00\u{00A0}€ le 05/04/2027")
        XCTAssertEqual(Prelevements.libelleNature(l[0].nature), "Annonce spécifique")
        XCTAssertEqual(Prelevements.libelleNature(l[1].nature), "Annonce annuelle")
    }

    func testDefiDeSignature() async throws {
        let defi = """
        {"defi_id":"d1","options":{"publicKey":{"challenge":"Y2hhbGxlbmdl","rpId":"scolia.fr"}},"texte":"J'autorise l'établissement…","texte_sha256":"ab","intention":"mandat"}
        """
        let s = FauxServeur(["POST /paiements/mandats/m1/signature/demarrage": (200, defi)])
        let d = try await client(s).defiMandat("m1")
        XCTAssertEqual(d.defiId, "d1")
        XCTAssertEqual(d.texte, "J'autorise l'établissement…")
        XCTAssertEqual(Prelevements.intentionSigner("m1", "d1"), "mandat-signature:m1:d1")
    }

    func testDecodeIncidentsEtRegles() async throws {
        let json = """
        [{"id":"i1","numero":3,"type_rtransaction":"reject","foyer_id":"f1","foyer":"Famille Dupont","montant_centimes":10000,"date_reglement":"2027-03-05",
          "libelle_motif":"Provision insuffisante","explication":"Le prélèvement de 100,00 € a été rejeté.","suite":"representation","mandat_suspendu":false,"saisi_le":"2027-03-06T10:00:00Z","champ_futur":1},
         {"id":"i2","numero":4,"type_rtransaction":"refund","montant_centimes":500,"date_reglement":"2027-03-05","libelle_motif":"Contestation","explication":"Remboursé.","suite":"echeance_rouverte","mandat_suspendu":true}]
        """
        let s = FauxServeur(["GET /paiements/mes-incidents": (200, json)])
        let l = try await client(s).mesIncidentsPrelevement()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(l[0].libelleMotif, "Provision insuffisante")
        XCTAssertEqual(Prelevements.libelleIncident(l[0].nature), "Prélèvement rejeté")
        XCTAssertEqual(Prelevements.libelleIncident(l[1].nature), "Prélèvement remboursé")
        XCTAssertEqual(Prelevements.libelleSuite(l[0].suite), "L'échéance sera annoncée de nouveau.")
        XCTAssertEqual(Prelevements.aRegler(l), 1)
        XCTAssertTrue(l[1].mandatSuspendu)
    }

    func testDecodeCreditsFamilleEtLibelles() async throws {
        let json = """
        [{"id":"c1","foyer_id":"f1","foyer":"Famille Dupont","libelle_origine":"Trop-perçu","reste_centimes":2000,"cree_le":"2027-03-06T10:00:00Z","iban_masque":"FR76 **** 2606",
          "remboursements":[{"id":"r1","montant_centimes":4000,"mode":"virement","statut":"attente_seconde_validation","demande_le":"2027-03-06T10:00:00Z","execute_le":null,"champ_futur":1}]},
         {"id":"c2","foyer":"Famille Dupont","libelle_origine":"Caution","reste_centimes":500,"remboursements":[]}]
        """
        let s = FauxServeur(["GET /paiements/mes-credits": (200, json)])
        let l = try await client(s).mesCreditsFamille()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(l[0].ibanMasque, "FR76 **** 2606")
        XCTAssertEqual(Prelevements.totalCredits(l), 2500)
        XCTAssertEqual(Prelevements.libelleRemboursement(l[0].remboursements[0].statut), "Demande reçue, en cours de validation")
        XCTAssertEqual(Prelevements.libelleRemboursement("execute"), "Effectué")
        XCTAssertEqual(Prelevements.libelleRemboursement("rejete"), "Refusé par la banque : le montant est de nouveau disponible")
        XCTAssertFalse(Prelevements.libelleRemboursement("attente_seconde_validation").contains("seconde"))
    }

    func testDecodePlansFamilleEtLibelles() async throws {
        let json = """
        [{"id":"p1","numero":1,"foyer_id":"f1","foyer":"Famille Dupont","origine":"comptabilite","statut":"propose","total_centimes":30000,"nb_echeances":3,
          "texte":"Texte du plan","texte_sha256":"abc","cree_le":"2027-03-06T10:00:00Z","echeances":[{"rang":1,"date_echeance":"2027-04-05","montant_centimes":10000,"manquee_le":null,"champ_futur":1}]},
         {"id":"p2","foyer":"Famille Dupont","statut":"refuse","total_centimes":100,"nb_echeances":2,"echeances":[]}]
        """
        let s = FauxServeur(["GET /paiements/mes-plans": (200, json)])
        let l = try await client(s).mesPlansPaiement()
        XCTAssertEqual(l.count, 2)
        XCTAssertEqual(l[0].nbEcheances, 3)
        XCTAssertEqual(l[0].echeances[0].montantCentimes, 10000)
        XCTAssertEqual(Prelevements.plansVisibles(l).count, 1)
        XCTAssertFalse(Prelevements.libellePlan("revocation_proposee").contains("révoc"))
        XCTAssertTrue(Prelevements.libellePlan("propose").contains("signez"))
    }
}
