import Foundation

// Actions à la suite (socle 30, CH6), miroir de `AssistantPlans.kt` : de 2 à 5 étapes (messages, absences annoncées), une carte
// à la fois ; la suivante ne se prépare qu'après la précédente.

public struct EtapePlanIa: Decodable, Equatable, Sendable {
    public let rang: Int
    public let commandeCode: String?
    public let etat: String
    public let brouillonId: String?
}

public struct PlanIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let etapes: [EtapePlanIa]
}

struct NouveauPlanIaBody: Encodable { let commandes: [String] }
struct BrouillonMessageBody: Encodable { let filId: String; let corps: String }
struct IdCree: Decodable { let id: String }
struct CarteEtape: Decodable { let brouillonId: String }

public enum PlansIa {
    public static let titre = "Actions à la suite"
    public static let explication = "De 2 à 5 étapes, une carte à la fois : chacune ne s'exécute que quand vous la confirmez."
    public static let commande = "message.envoyer_brouillon"
    public static let minimum = 2
    public static let maximum = 5

    public static func libelleAction(_ commande: String?) -> String {
        commande == AbsenceAnnoncee.commande ? "Absence annoncée" : "Message"
    }

    public static func libelleEtape(_ etat: String) -> String {
        switch etat {
        case "prevue": return "À préparer"
        case "preparee": return "Carte à confirmer"
        case "executee": return "Fait"
        case "abandonnee": return "Arrêté"
        case "echec": return "Échec"
        default: return "—"
        }
    }

    public static func avancement(_ p: PlanIa) -> String {
        let n = p.etapes.filter { $0.etat == "executee" }.count
        let s = n > 1 ? "s" : ""
        return "\(n) étape\(s) faite\(s) sur \(p.etapes.count)"
    }

    /// La première étape qui n'est pas terminée.
    public static func courante(_ p: PlanIa) -> EtapePlanIa? {
        p.etapes.first { $0.etat == "prevue" || $0.etat == "preparee" }
    }
}

public extension ApiClient {
    func plansIa() async throws -> [PlanIa] { try await get("/ia/plans") }

    func planIa(_ id: String) async throws -> PlanIa { try await get("/ia/plans/\(seg(id))") }

    func creerPlanIa(_ commandes: [String], cle: String? = nil) async throws -> PlanIa {
        let corps = NouveauPlanIaBody(commandes: commandes)
        return try decoder(try await envoyer("POST", "/ia/plans", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func arreterPlanIa(_ id: String, rang: Int, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/ia/plans/\(seg(id))/etapes/\(rang)", corps: Data("{\"vers\":\"abandonnee\"}".utf8), cle: cle)
    }

    /// Prépare la carte d'une étape d'absence annoncée ; rien n'est enregistré avant la confirmation.
    func preparerEtapeAbsenceIa(_ plan: String, rang: Int, corps: PreparerBrouillonIaBody, cle: String? = nil) async throws -> String {
        let c: CarteEtape = try decoder(try await envoyer("POST", "/ia/plans/\(seg(plan))/etapes/\(rang)/preparer", corps: try Self.encodeur.encode(corps), cle: cle))
        return c.brouillonId
    }

    /// Enregistre le message comme brouillon de messagerie puis prépare la carte de l'étape ; **rien n'est envoyé**.
    /// Rend l'identifiant de la carte ; refusée, le brouillon de messagerie est retiré.
    func preparerEtapeIa(_ plan: String, rang: Int, filId: String, texte: String, cle: String? = nil) async throws -> String {
        let b: IdCree = try decoder(try await envoyer("POST", "/messagerie/brouillons", corps: try Self.encodeur.encode(BrouillonMessageBody(filId: filId, corps: texte)), cle: cle))
        let corps = try JSONSerialization.data(withJSONObject: ["parametres": [["nom": "brouillon_id", "uuid": b.id]]])
        do {
            let c: CarteEtape = try decoder(try await envoyer("POST", "/ia/plans/\(seg(plan))/etapes/\(rang)/preparer", corps: corps, cle: cle.map { "\($0)-carte" }))
            return c.brouillonId
        } catch ErreurApi.horsLigne {
            // Coupure : on ne sait pas si la carte existe, le brouillon reste (la clé rejouée rend la même réponse).
            throw ErreurApi.horsLigne
        } catch {
            _ = try? await envoyer("DELETE", "/messagerie/brouillons/\(seg(b.id))", corps: nil)
            throw error
        }
    }
}
