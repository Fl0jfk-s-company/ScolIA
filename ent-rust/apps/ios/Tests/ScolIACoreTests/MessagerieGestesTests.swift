import XCTest
@testable import ScolIACore

/// Gestes sur une conversation, miroir de `MessagerieGestesTest.kt`.
final class MessagerieGestesTests: XCTestCase {
    func mot(_ id: String, _ le: String, requise: Bool = true, complete: Bool = false, moi: Bool = false) -> MotCarnet {
        MotCarnet(messageId: id, filId: "f", eleveId: "e", typeMot: "information", corps: "texte", creeLe: le,
                  signatureRequise: requise, signatureComplete: complete, signeParMoi: moi)
    }

    func testSeulsLesMotsQuiAttendentMaSignature() {
        let mots = [
            mot("b", "2026-12-02T10:00:00Z"),
            mot("signe", "2026-12-01T10:00:00Z", moi: true),
            mot("complet", "2026-12-01T10:00:00Z", complete: true),
            mot("sans", "2026-12-01T10:00:00Z", requise: false),
            mot("a", "2026-12-01T09:00:00Z"),
        ]
        XCTAssertEqual(MessagerieGestes.aSigner(mots).map(\.messageId), ["a", "b"])
    }

    func testOnNeGereQueSesMessagesNonRetires() {
        XCTAssertTrue(MessagerieGestes.peutGerer(auteurUserId: "u", corps: "bonjour", moi: "u"))
        XCTAssertFalse(MessagerieGestes.peutGerer(auteurUserId: "v", corps: "bonjour", moi: "u"))
        XCTAssertFalse(MessagerieGestes.peutGerer(auteurUserId: "u", corps: MessagerieGestes.messageRetire, moi: "u"))
    }

    func testSignalementSurLaRouteDuWeb() async throws {
        let s = FauxServeur(["POST /messagerie/fils/f1/signalements": (201, #"{"fil_gele":true,"rappel":"3018"}"#)])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle" })
        let p = try await c.signalerConversation("f1", motif: "harcelement")
        XCTAssertEqual(
            MessagerieGestes.annonceSignalement(p),
            "Signalement enregistré, la direction est prévenue. La conversation est conservée en l'état. Vous pouvez aussi appeler le 3018."
        )
    }
}
