import XCTest
@testable import ScolIACore

/// Support ScolIA (socle 28, MS8), miroir de `SupportTest.kt`.
final class SupportTests: XCTestCase {
    private func me(_ role: String) -> Me {
        Me(userId: "u", email: "x@y.fr", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete", assurance: "passkey", client: "mobile", passkeyObligatoire: false)
    }
    private let droit = [Droit(action: "support.demander", portee: "etablissement")]
    private func client(_ s: FauxServeur) -> ApiClient { ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }) }

    func testVisibleAvecLeDroitSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: droit).modules.contains(.support))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: []).modules.contains(.support))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).modules.contains(.support))
    }

    func testCeQueLaDirectionAccordeSeLitAvantDeSigner() {
        let a = AutorisationSupport(id: "a", domaines: ["structure", "notes"], dureeMinutes: 90, sujet: "5e B", etat: "demandee")
        XCTAssertEqual(Support.portee(a), [
            "Ce qui s'ouvre, en lecture seule : Classes et élèves inscrits, Évaluations (sans les notes)",
            "Limité à : 5e B", "Les noms sont masqués", "Pendant 1 h 30 au plus",
        ])
        XCTAssertEqual([45, 60, 240].map(Support.duree), ["45 minutes", "1 heure", "4 heures"])
        let l = [AutorisationSupport(id: "t", etat: "terminee"), AutorisationSupport(id: "o", etat: "accordee", finLe: "2027-01-11T10:05:00Z"), a]
        XCTAssertEqual(Support.trier(l).map(\.id), ["a", "o", "t"])
        XCTAssertEqual(Support.etatAutorisation(l[1]), "En cours, se ferme le 11/01/2027 à 11:05")
        XCTAssertEqual(Support.aDecider(VueSupport(autorisations: l, peutAutoriser: true)), 1)
        XCTAssertEqual(Support.aDecider(VueSupport(autorisations: l)), 0)
        XCTAssertTrue(Support.valide("Panne", "Texte"))
        XCTAssertFalse(Support.valide("ab", "Texte"))
        XCTAssertFalse(Support.valide("Panne", " "))
    }

    func testLeMotDePasseNeSEcritNullePartEtUnRefusNeFermePasLaSession() async throws {
        XCTAssertFalse(String(describing: DeciderAutorisationSupport(accorder: true, motDePasse: "secret")).contains("secret"))
        let s = FauxServeur(["PUT /support/autorisations/a1": (403, "Mot de passe actuel incorrect.")])
        do {
            try await client(s).deciderAutorisationSupport("a1", DeciderAutorisationSupport(accorder: true, motDePasse: "faux"))
            XCTFail("refus attendu")
        } catch ErreurApi.interdit {}
        XCTAssertTrue(String(decoding: s.recues[0].corps ?? Data(), as: UTF8.self).contains(#""mot_de_passe":"faux""#))
    }

    func testLaPasskeyRemplaceLeMotDePasse() async throws {
        let s = FauxServeur([
            "POST /auth/passkey/confirmer/start": (200, #"{"token":"t1","options":\#(optionsConnexion),"expires_at":"2027-01-11T10:05:00Z"}"#),
            "POST /auth/passkey/confirmer/finish": (200, #"{"preuve":"p1"}"#),
        ])
        let p = try await client(s).confirmerParPasskey(FauxPasskey(), rpId: "scolia.fr")
        XCTAssertEqual(p, "p1")
        XCTAssertTrue(String(decoding: s.recues.last?.corps ?? Data(), as: UTF8.self).contains(#""token":"t1""#))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("support", cas: [
            "lire": {
                let v = try await $0.support()
                XCTAssertEqual(Support.aDecider(v), 1)
                XCTAssertEqual(v.demandes?.first?.messages?.last?.editeur, true)
                XCTAssertEqual(v.autorisations.map { Support.rapport($0[1]) }, ["11/01/2027 à 10:10 : Classes et élèves inscrits, 28 lignes"])
            },
            "ouvrir": {
                let n = try await $0.ouvrirDemandeSupport(OuvrirDemandeSupport(categorie: "panne", gravite: "genant", objet: "Objet", texte: "Texte"))
                XCTAssertEqual(n, 13)
            },
            "ecrire": { try await $0.ecrireDemandeSupport("d1", "Merci") },
            "changer": { try await $0.changerDemandeSupport("d1", "close") },
            "decider": { try await $0.deciderAutorisationSupport("a1", DeciderAutorisationSupport(accorder: false)) },
            "revoquer": { try await $0.couperAutorisationSupport("a1") },
        ])
    }
}
