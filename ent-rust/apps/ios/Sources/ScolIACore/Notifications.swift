import Foundation

// Préférences de notification (socle 8, D0), miroir de `Notifications.kt`. Sources : `ent-db/src/notifications.rs`,
// `ent-api/src/communication_s28.rs` (`GET|PUT /notifications/preferences`, `GET /notifications/envois`). Chaque personne
// règle **les siennes** ; le serveur valide. Les envois listés ne montrent ni adresse ni numéro. SMS désactivé par défaut.

/// `GET|PUT /notifications/preferences`. Heures calmes en minutes depuis minuit, les deux ou aucune.
public struct PreferencesNotif: Codable, Equatable, Sendable {
    public var email: Bool
    public var sms: Bool
    public var push: Bool
    /// `immediat` ou `quotidien` (résumé unique, e-mail et push seulement).
    public var resume: String
    public var calmeDebut: Int?
    public var calmeFin: Int?
    public init(email: Bool = true, sms: Bool = false, push: Bool = true, resume: String = "immediat", calmeDebut: Int? = nil, calmeFin: Int? = nil) {
        self.email = email; self.sms = sms; self.push = push; self.resume = resume; self.calmeDebut = calmeDebut; self.calmeFin = calmeFin
    }
    enum CodingKeys: String, CodingKey { case email, sms, push, resume, calmeDebut, calmeFin }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        email = try c.decodeIfPresent(Bool.self, forKey: .email) ?? true
        sms = try c.decodeIfPresent(Bool.self, forKey: .sms) ?? false
        push = try c.decodeIfPresent(Bool.self, forKey: .push) ?? true
        resume = try c.decodeIfPresent(String.self, forKey: .resume) ?? "immediat"
        calmeDebut = try c.decodeIfPresent(Int.self, forKey: .calmeDebut)
        calmeFin = try c.decodeIfPresent(Int.self, forKey: .calmeFin)
    }
}

/// Un des quatre sujets (`absences`, `travail`, `argent`, `vie`) ; `personnalise == false` : il suit le réglage général.
public struct LigneNotif: Codable, Equatable, Identifiable, Sendable {
    public var ligne: String
    public var personnalise: Bool
    public var email: Bool
    public var sms: Bool
    public var push: Bool
    public var quotidien: Bool
    public var id: String { ligne }
    public init(ligne: String, personnalise: Bool = false, email: Bool = true, sms: Bool = false, push: Bool = true, quotidien: Bool = false) {
        self.ligne = ligne; self.personnalise = personnalise; self.email = email; self.sms = sms; self.push = push; self.quotidien = quotidien
    }
}

/// `GET|PUT /notifications/reglages-fins`.
public struct ReglagesFinsNotif: Codable, Equatable, Sendable {
    public var calmeWeDebut: Int?
    public var calmeWeFin: Int?
    public var lignes: [LigneNotif]
    public init(calmeWeDebut: Int? = nil, calmeWeFin: Int? = nil, lignes: [LigneNotif] = []) {
        self.calmeWeDebut = calmeWeDebut; self.calmeWeFin = calmeWeFin; self.lignes = lignes
    }
}

/// `GET /notifications/envois` : un envoi récent à moi-même.
public struct EnvoiNotif: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let canal: String
    public let kind: String
    public let titre: String
    public let statut: String
    public let motif: String?
    public let planifiePour: String
    public let traiteLe: String?
    public init(id: String, canal: String, kind: String = "", titre: String, statut: String, motif: String? = nil, planifiePour: String, traiteLe: String? = nil) {
        self.id = id; self.canal = canal; self.kind = kind; self.titre = titre; self.statut = statut; self.motif = motif
        self.planifiePour = planifiePour; self.traiteLe = traiteLe
    }
    enum CodingKeys: String, CodingKey { case id, canal, kind, titre, statut, motif, planifiePour, traiteLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        canal = try c.decode(String.self, forKey: .canal)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        titre = try c.decode(String.self, forKey: .titre)
        statut = try c.decode(String.self, forKey: .statut)
        motif = try c.decodeIfPresent(String.self, forKey: .motif)
        planifiePour = try c.decode(String.self, forKey: .planifiePour)
        traiteLe = try c.decodeIfPresent(String.self, forKey: .traiteLe)
    }
}

public extension Module {
    /// Préférences de notification : canaux, résumé quotidien, heures calmes, derniers envois. Tous les profils.
    static let notifications = Module(id: "notifications", titre: "Mes notifications", ordre: 210, symbole: "bell")
}

public let declarationNotifications = DeclarationModule(.notifications) { _ in true }

/// Logique d'écran pure (testée hors iOS). Le serveur valide tout de nouveau et reste la référence.
public enum Notifications {
    public static let messageCoupure = "La connexion a échoué : vos réglages ne sont peut-être pas enregistrés. Rouvrez l'écran pour vérifier, puis recommencez si besoin."
    public static let resumeImmediat = "immediat"
    public static let resumeQuotidien = "quotidien"

    /// Minutes depuis minuit → `22:30`.
    public static func heure(_ minutes: Int) -> String { String(format: "%02d:%02d", minutes / 60, minutes % 60) }

    /// `22:30`, `22h30`, `7:00` ; `nil` si illisible ou hors 00:00–23:59 (deux chiffres pour les minutes).
    public static func minutes(_ saisie: String) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "h", with: ":").replacingOccurrences(of: "H", with: ":")
        let p = t.components(separatedBy: ":")
        guard p.count == 2, p[1].count == 2, (1...2).contains(p[0].count), let h = Int(p[0]), let m = Int(p[1]) else { return nil }
        return (0...23).contains(h) && (0...59).contains(m) ? h * 60 + m : nil
    }

    /// Erreur de saisie des heures calmes (les deux ou aucune, début différent de fin), `nil` si valide.
    public static func erreurCalme(debut: String, fin: String) -> String? {
        let d = debut.trimmingCharacters(in: .whitespaces).isEmpty
        let f = fin.trimmingCharacters(in: .whitespaces).isEmpty
        if d && f { return nil }
        if d || f { return "Indiquez le début et la fin des heures calmes, ou laissez les deux vides." }
        guard let a = minutes(debut) else { return "Début des heures calmes illisible (exemple : 22:00)." }
        guard let b = minutes(fin) else { return "Fin des heures calmes illisible (exemple : 07:00)." }
        return a == b ? "Le début et la fin des heures calmes doivent être différents." : nil
    }

    /// Le résumé quotidien ne vaut que pour l'e-mail et le push : sans eux, il n'y a rien à résumer.
    public static func resumeSansEffet(_ p: PreferencesNotif) -> Bool { p.resume == resumeQuotidien && !p.email && !p.push }

    /// Corps de `PUT` : les heures calmes sont normalisées (`nil` si vides). Suppose `erreurCalme` nul.
    public static func corps(email: Bool, sms: Bool, push: Bool, resume: String, debut: String, fin: String) -> PreferencesNotif {
        PreferencesNotif(email: email, sms: sms, push: push, resume: resume,
                         calmeDebut: debut.trimmingCharacters(in: .whitespaces).isEmpty ? nil : minutes(debut),
                         calmeFin: fin.trimmingCharacters(in: .whitespaces).isEmpty ? nil : minutes(fin))
    }

    public static func libelleSujet(_ code: String) -> String {
        switch code {
        case "absences": return "Absences et retards"
        case "travail": return "Notes et travail"
        case "argent": return "Argent et documents"
        default: return "Vie de l'établissement"
        }
    }

    /// Un sujet personnalisé garde au moins un canal.
    public static func sujetSansCanal(_ r: ReglagesFinsNotif) -> Bool { r.lignes.contains { $0.personnalise && !$0.email && !$0.sms && !$0.push } }

    public static func libelleCanal(_ c: String) -> String {
        switch c {
        case "email": return "E-mail"
        case "sms": return "SMS"
        case "push": return "Notification sur le téléphone"
        default: return c
        }
    }

    /// Statuts du serveur : `en_attente`, `envoi`, `envoye`, `simule`, `echec`, `ignore`, `plafonne`, `regroupe`, `annule`.
    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_attente", "envoi": return "En attente"
        case "envoye", "simule": return "Envoyé"
        case "echec": return "Échec"
        case "annule": return "Annulé"
        case "regroupe": return "Regroupé dans un résumé"
        case "ignore", "plafonne": return "Non envoyé"
        default: return s
        }
    }

    public static func libelleEnvoi(_ e: EnvoiNotif, fuseau: TimeZone = .current) -> String {
        "\(libelleCanal(e.canal)) · \(libelleStatut(e.statut)) · \(Individu.dateHeure(e.traiteLe ?? e.planifiePour, fuseau: fuseau))"
    }

    public static func intention(_ p: PreferencesNotif) -> String {
        "notif-prefs:\(p.email):\(p.sms):\(p.push):\(p.resume):\(p.calmeDebut.map(String.init) ?? "nil"):\(p.calmeFin.map(String.init) ?? "nil")"
    }
}

public extension ApiClient {
    func mesPreferencesNotif() async throws -> PreferencesNotif { try await get("/notifications/preferences") }

    /// Remplace les réglages ; `cle` : même clé pour le même réglage tant que l'issue est incertaine.
    func definirPreferencesNotif(_ p: PreferencesNotif, cle: String? = nil) async throws -> PreferencesNotif {
        try decoder(try await envoyer("PUT", "/notifications/preferences", corps: try Self.encodeur.encode(p), cle: cle))
    }

    func mesReglagesFinsNotif() async throws -> ReglagesFinsNotif { try await get("/notifications/reglages-fins") }

    func definirReglagesFinsNotif(_ r: ReglagesFinsNotif, cle: String? = nil) async throws -> ReglagesFinsNotif {
        try decoder(try await envoyer("PUT", "/notifications/reglages-fins", corps: try Self.encodeur.encode(r), cle: cle))
    }

    func mesEnvoisNotif() async throws -> [EnvoiNotif] { try await get("/notifications/envois") }
}
