import XCTest
@testable import ScolIACore

/// « Familles à prévenir » et « Message à tous » : miroir d'`EnvoisMobileTest.kt`.
final class EnvoisMobileTests: XCTestCase {
    private func visible(_ d: DeclarationModule, _ droits: [Droit], _ profil: Profil = .personnel) -> Bool {
        d.visiblePour(ContexteModule(profil: profil, droits: droits, enseigne: false, dejaVisibles: []))
    }

    func testVisibiliteSelonLesDroits() {
        let voir = Droit(action: "notifications.avis_voir", portee: "etablissement")
        XCTAssertTrue(visible(FamillesAPrevenir.declaration, [voir]))
        XCTAssertFalse(visible(FamillesAPrevenir.declaration, [Droit(action: "notifications.avis_voir", portee: "mes_classes")]))
        XCTAssertFalse(visible(FamillesAPrevenir.declaration, [voir], .famille))
        XCTAssertTrue(visible(MessageATous.declaration, [Droit(action: "notifications.diffuser", portee: "etablissement")]))
        XCTAssertTrue(visible(MessageATous.declaration, [Droit(action: "notifications.diffusion.valider", portee: "etablissement")]))
        XCTAssertFalse(visible(MessageATous.declaration, []))
    }

    func testSaisieEtGestes() {
        XCTAssertEqual(MessageATous.erreur(titre: " ", texte: "x", classeChoisie: false, parClasse: false), "Donnez un titre.")
        XCTAssertEqual(MessageATous.erreur(titre: "t", texte: "", classeChoisie: false, parClasse: false), "Écrivez le message.")
        XCTAssertEqual(MessageATous.erreur(titre: "t", texte: "x", classeChoisie: false, parClasse: true), "Choisissez la classe.")
        XCTAssertNil(MessageATous.erreur(titre: "t", texte: "x", classeChoisie: true, parClasse: true))
        XCTAssertEqual(MessageATous.gestes("en_attente_validation").map(\.0), ["valider", "annuler"])
        XCTAssertEqual(MessageATous.gestes("en_attente_validation", peutValider: false).map(\.0), ["annuler"])
        XCTAssertTrue(MessageATous.gestes("terminee").isEmpty)
        XCTAssertEqual(["apercu", "en_attente_validation", "terminee"].map(MessageATous.aRelire), [true, true, false])
    }

    func testFixturesDesFamillesAPrevenir() async throws {
        try await ContratModule.verifier("familles_a_prevenir", cas: [
            "bilan": { _ = try await $0.bilanAvis() },
            "a_prevenir": { _ = try await $0.famillesAPrevenir() },
            "resultat": { try await $0.noterResultatAppel("a", resultat: "joint") },
            "sms": { _ = try await $0.smsRecus() },
            "traiter": { try await $0.traiterSms("s") },
        ])
    }

    func testFixturesDesMessagesATous() async throws {
        try await ContratModule.verifier("message_a_tous", cas: [
            "liste": { let d = try await $0.diffusionsPreparees(); XCTAssertEqual(d.first?.texte, "Le car de 17 h partira à 17 h 30.") },
            "apercu": { _ = try await $0.apercuDiffusion(DemandeDiffusion(titre: "t", texte: "x", audienceType: "etablissement", cible: "familles")) },
            "confirmer": { _ = try await $0.confirmerDiffusion("d", empreinte: "abc123") },
            "valider": { try await $0.gesteDiffusion("d", "valider") },
            "suivi": { _ = try await $0.suiviDiffusion("d") },
            "classes": { _ = try await $0.classesPourDiffusion("2026-12-28") },
        ])
    }
}
