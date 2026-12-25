import XCTest
@testable import ScolIACore

/// Comptabilité CG3 : demandes d'achat sur mobile, miroir de `DemandesAchatTest.kt`.
final class DemandesAchatTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func d(_ etat: String, _ depassement: Bool = false) -> DemandeAchat {
        DemandeAchat(id: "1", numero: "DA-1", objet: "Papier", etat: etat, totalTtcCentimes: 12000, etapeAttendue: "responsable", depassement: depassement)
    }

    func testModulePourQuiDemandeOuValide() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "achats.demander", portee: "etablissement")]).contient(.demandesAchat))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "achats.valider", portee: "etablissement")]).contient(.demandesAchat))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "discipline.observer", portee: "mes_classes")]).contient(.demandesAchat))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: [Droit(action: "achats.demander", portee: "etablissement")]).contient(.demandesAchat))
    }

    func testMontantsEnCentimes() {
        XCTAssertEqual(DemandesAchat.centimes("12,5"), 1250)
        XCTAssertEqual(DemandesAchat.centimes(" 12.50 "), 1250)
        XCTAssertEqual(DemandesAchat.centimes("5"), 500)
        XCTAssertNil(DemandesAchat.centimes("12,345"))
        XCTAssertNil(DemandesAchat.centimes("-3"))
        XCTAssertNil(DemandesAchat.centimes("abc"))
        XCTAssertEqual(DemandesAchat.euros(1250), "12,50 €")
        XCTAssertEqual(DemandesAchat.euros(5), "0,05 €")
        XCTAssertEqual(DemandesAchat.euros(-320), "-3,20 €")
    }

    func testSaisieValideeAvantEnvoi() throws {
        let b = try XCTUnwrap(DemandesAchat.corps(objet: " Papier ", designation: "Ramette A4", quantite: "20", prixHt: "5,00", fournisseur: " ", lieu: "Secrétariat", justification: "", categorie: "FOURNITURES"))
        XCTAssertEqual(b.objet, "Papier")
        XCTAssertNil(b.fournisseurSuggere)
        XCTAssertEqual(b.lieuLivraison, "Secrétariat")
        XCTAssertEqual(b.lignes, [LigneDemandeAchatBody(designation: "Ramette A4", quantite: 20, puHtCentimes: 500, categorieCode: "FOURNITURES")])
        XCTAssertNil(DemandesAchat.corps(objet: "", designation: "x", quantite: "1", prixHt: "1", fournisseur: "", lieu: "", justification: "", categorie: "C"))
        XCTAssertNil(DemandesAchat.corps(objet: "o", designation: "", quantite: "1", prixHt: "1", fournisseur: "", lieu: "", justification: "", categorie: "C"))
        XCTAssertNil(DemandesAchat.corps(objet: "o", designation: "x", quantite: "0", prixHt: "1", fournisseur: "", lieu: "", justification: "", categorie: "C"))
        XCTAssertNil(DemandesAchat.corps(objet: "o", designation: "x", quantite: "10000", prixHt: "1", fournisseur: "", lieu: "", justification: "", categorie: "C"))
        XCTAssertNil(DemandesAchat.corps(objet: "o", designation: "x", quantite: "1", prixHt: "0", fournisseur: "", lieu: "", justification: "", categorie: "C"))
        XCTAssertNil(DemandesAchat.corps(objet: String(repeating: "o", count: 201), designation: "x", quantite: "1", prixHt: "1", fournisseur: "", lieu: "", justification: "", categorie: "C"))
    }

    func testEtatsOrdreEtGestesPermis() {
        let l = DemandesAchat.ordonner([d("validee"), d("soumise"), d("brouillon"), d("a_completer")])
        XCTAssertEqual(l.map(\.etat), ["a_completer", "brouillon", "soumise", "validee"])
        XCTAssertTrue(DemandesAchat.soumettable(d("brouillon")))
        XCTAssertTrue(DemandesAchat.soumettable(d("a_completer")))
        XCTAssertFalse(DemandesAchat.soumettable(d("soumise")))
        XCTAssertTrue(DemandesAchat.annulable(d("soumise")))
        XCTAssertFalse(DemandesAchat.annulable(d("validee")))
        XCTAssertTrue(DemandesAchat.decidable(d("soumise")))
        XCTAssertFalse(DemandesAchat.decidable(d("brouillon")))
        XCTAssertEqual(DemandesAchat.detail(d("soumise", true)), "En attente de validation · 120,00 € TTC · chez le responsable · dépasse le disponible")
        XCTAssertFalse(DemandesAchat.motifRecevable("  "))
        XCTAssertTrue(DemandesAchat.motifRecevable("Hors budget"))
        XCTAssertFalse(DemandesAchat.motifRecevable(String(repeating: "m", count: 301)))
        let ctl = ControleAchat(depassement: true)
        XCTAssertFalse(DemandesAchat.motifObligatoireValider(d("soumise", true), ctl))
        XCTAssertTrue(DemandesAchat.motifObligatoireValider(DemandeAchat(id: "1", numero: "DA-1", objet: "Papier", etat: "soumise", totalTtcCentimes: 12000, etapeAttendue: "direction", depassement: true), ctl))
        XCTAssertEqual(DemandesAchat.categoriesChoisissables([CategorieAchat(id: "1", code: "A", libelle: "a"), CategorieAchat(id: "2", code: "B", libelle: "b", actif: false)]).map(\.code), ["A"])
    }

    func testAlertesDuControle() {
        let c = ControleAchat(
            disponibles: [DisponibleCompteAchat(compteNumero: "606400", compteLibelle: "Fournitures", budgete: true, disponibleApresCentimes: -2000), DisponibleCompteAchat(compteNumero: "215", compteLibelle: "Matériel", budgete: false, disponibleApresCentimes: -5)],
            depassement: true, doublonProbable: "DA-0009", devisRequis: true, devisFournis: 1, seuilDevisCentimes: 150000, niveauRequis: "direction")
        let a = DemandesAchat.alertes(c)
        XCTAssertEqual(a.count, 4)
        XCTAssertTrue(a[0].contains("606400 -20,00 €") && !a[0].contains("215"))
        XCTAssertTrue(a[1].contains("DA-0009"))
        XCTAssertTrue(a[2].contains("1 fourni"))
        XCTAssertEqual(DemandesAchat.alertes(ControleAchat()), [])
    }

    func testRequetesEtCles() async throws {
        let vide = #"{"demande":{"id":"1","numero":"DA-1","objet":"o","etat":"soumise","total_ttc_centimes":0,"depassement":false,"nb_devis":0},"lignes":[],"validations":[],"controles":{"disponibles":[],"depassement":false,"devis_requis":false,"devis_fournis":0,"seuil_devis_centimes":0,"niveau_requis":"responsable"}}"#
        let s = FauxServeur([
            "POST /comptabilite/achats/demandes/1/soumettre": (200, vide),
            "POST /comptabilite/achats/demandes/1/refuser": (200, vide),
            "POST /comptabilite/achats/demandes/1/valider": (200, vide),
        ])
        let c = client(s)
        _ = try await c.soumettreDemandeAchat("1", cle: "k1")
        _ = try await c.refuserDemandeAchat("1", motif: " Hors budget ", cle: "k2")
        _ = try await c.validerDemandeAchat("1", motif: nil, cle: "k3")
        func corps(_ i: Int) -> String { String(data: s.recues[i].corps ?? Data(), encoding: .utf8) ?? "" }
        XCTAssertEqual(corps(0), "{}")
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k1")
        XCTAssertEqual(corps(1), #"{"motif":"Hors budget"}"#)
        XCTAssertEqual(s.recues[1].entetes["Idempotency-Key"], "k2")
        XCTAssertEqual(corps(2), "{}")
        XCTAssertNotEqual(DemandesAchat.intention("refuser", "1", motif: "a"), DemandesAchat.intention("refuser", "1", motif: "b"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let corps = CreerDemandeAchatBody(objet: "Papier", lignes: [LigneDemandeAchatBody(designation: "Ramette", quantite: 20, puHtCentimes: 500, categorieCode: "FOURNITURES")])
        try await ContratModule.verifier("demandes_achat", cas: [
            "mes_demandes": { _ = try await $0.demandesAchat(portee: "mes") },
            "detail": { _ = try await $0.demandeAchat("00000000-0000-0000-0000-000000000001") },
            "creer": { _ = try await $0.creerDemandeAchat(corps) },
            "categories": { _ = try await $0.categoriesAchat() },
            "valider": { _ = try await $0.validerDemandeAchat("00000000-0000-0000-0000-000000000001") },
        ])
    }
}
