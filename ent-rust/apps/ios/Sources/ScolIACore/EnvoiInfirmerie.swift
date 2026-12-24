import Foundation

// MARK: Santé (socle 34, lot S2) : envoyer un élève à l'infirmerie, billet de retour
// Miroir de `EnvoiInfirmerie.kt`. Sources : `ent-db/src/sante_s2.rs` (`Envoyer`, `EnvoiSuivi`). Le serveur décide de tout (droit
// `sante.envoyer` sur l'élève, module santé actif, infirmerie ouverte, élève pas déjà pris en charge). Aucun motif n'est
// demandé ni rendu (donnée de santé). Lecture directe, aucune copie hors ligne.

public struct EnvoiInfirmerieBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let urgent: Bool
    public init(eleveId: String, urgent: Bool = false) { self.eleveId = eleveId; self.urgent = urgent }
}

public struct EnvoiSuivi: Codable, Equatable, Identifiable, Sendable {
    public let mouvementId: String
    public let eleveId: String
    public let eleveNom: String
    public let envoyeLe: String
    /// `en_route`, `non_arrive`, `retour_en_classe` ou `pris_en_charge`.
    public let statut: String
    public let retourLe: String?
    public var id: String { mouvementId }
    public init(mouvementId: String, eleveId: String, eleveNom: String, envoyeLe: String, statut: String, retourLe: String? = nil) {
        self.mouvementId = mouvementId; self.eleveId = eleveId; self.eleveNom = eleveNom; self.envoyeLe = envoyeLe
        self.statut = statut; self.retourLe = retourLe
    }
}

public extension Module {
    static let envoiInfirmerie = Module(id: "envoiInfirmerie", titre: "Envoyer à l'infirmerie", ordre: 124, symbole: "cross.case")
}

public enum EnvoiInfirmerie {
    public static let action = "sante.envoyer"

    /// Professeurs sur leurs classes, vie scolaire : `sante.envoyer` (la portée par élève est jugée par le serveur).
    public static let declaration = DeclarationModule(.envoiInfirmerie, priorite: 14) { c in
        c.profil == .personnel && c.a(action)
    }

    public static let messageCoupure = "La connexion a échoué : l'élève n'est peut-être pas parti. Regardez « Mes envois » avant de renvoyer (un second envoi du même élève est refusé), et appelez l'infirmerie si c'est urgent."
    public static let messageUrgent = "Urgent : l'élève passe en tête de la liste de l'infirmerie. Aucune alerte ne sonne : appelez-la. En cas de danger vital, appelez le 15 ou le 112."

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_route": return "En route vers l'infirmerie"
        case "non_arrive": return "Non arrivé : prévenir la vie scolaire"
        case "retour_en_classe": return "Revenu en classe"
        case "pris_en_charge": return "Pris en charge"
        default: return s
        }
    }

    /// Heure `HH:MM` (heure de l'appareil, ou du fuseau donné) ; le texte brut si illisible.
    public static func heure(_ iso: String, fuseau: TimeZone = .current) -> String {
        let a = ISO8601DateFormatter()
        a.formatOptions = [.withInternetDateTime]
        let b = ISO8601DateFormatter()
        b.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let d = a.date(from: iso) ?? b.date(from: iso) else { return iso }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = fuseau
        let c = cal.dateComponents([.hour, .minute], from: d)
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    public static func detail(_ e: EnvoiSuivi) -> String {
        var s = "Envoyé à \(heure(e.envoyeLe))"
        if let r = e.retourLe { s += " · retour à \(heure(r))" }
        return s
    }

    private static func rang(_ s: String) -> Int {
        switch s { case "non_arrive": return 0; case "en_route": return 1; default: return 2 }
    }

    /// Un élève « non arrivé » ou « en route » demande l'attention : en premier.
    public static func ordonner(_ l: [EnvoiSuivi]) -> [EnvoiSuivi] {
        l.sorted { (rang($0.statut), $1.envoyeLe) < (rang($1.statut), $0.envoyeLe) }
    }

    public static func question(_ eleve: String, urgent: Bool) -> String {
        urgent ? "Envoyer \(eleve) à l'infirmerie, en urgence ?" : "Envoyer \(eleve) à l'infirmerie ?"
    }

    public static func info(_ e: EnvoiSuivi) -> String { "\(e.eleveNom) est envoyé à l'infirmerie (\(heure(e.envoyeLe)))." }

    public static func intention(_ b: EnvoiInfirmerieBody) -> String { "infirmerie-envoi:\(b.eleveId):\(b.urgent)" }
}

public extension ApiClient {
    /// `GET /sante/mouvements/envois` : mes propres envois (billet de retour), sans motif.
    func mesEnvoisInfirmerie() async throws -> [EnvoiSuivi] { try await get("/sante/mouvements/envois") }

    func envoyerInfirmerie(_ corps: EnvoiInfirmerieBody, cle: String? = nil) async throws -> EnvoiSuivi {
        try decoder(try await envoyer("POST", "/sante/mouvements/envois", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
