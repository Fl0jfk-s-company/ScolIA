import Foundation

// Support ScolIA (socle 28, MS8), miroir de `Support.kt`. Routes `/support*`. L'équipe de l'éditeur ne voit aucune donnée sans l'accord
// de la direction : l'accord exige le mot de passe ou la passkey, le refus et la coupure se font d'un geste. Jamais en cache.

public struct MessageSupport: Decodable, Equatable, Sendable {
    public let auteur: String?
    public let editeur: Bool?
    public let texte: String?
    public let le: String?
}

public struct DemandeSupport: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let numero: Int?
    public let objet: String?
    public let etat: String?
    public let prisePar: String?
    public let enRetard: Bool?
    public let messages: [MessageSupport]?
}

public struct ConsultationSupport: Decodable, Equatable, Sendable {
    public let domaine: String?
    public let lignes: Int?
    public let nomsVisibles: Bool?
    public let le: String?
}

public struct AutorisationSupport: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let demandeNumero: Int?
    public let demandeObjet: String?
    public let intervenant: String?
    public let motif: String?
    public let domaines: [String]?
    public let dureeMinutes: Int?
    public let nomsVisibles: Bool?
    public let sujet: String?
    public let etat: String?
    public let finLe: String?
    public let consultations: [ConsultationSupport]?
    public init(id: String, demandeNumero: Int? = nil, demandeObjet: String? = nil, intervenant: String? = nil, motif: String? = nil,
                domaines: [String]? = nil, dureeMinutes: Int? = nil, nomsVisibles: Bool? = false, sujet: String? = nil, etat: String? = nil,
                finLe: String? = nil, consultations: [ConsultationSupport]? = nil) {
        self.id = id; self.demandeNumero = demandeNumero; self.demandeObjet = demandeObjet; self.intervenant = intervenant
        self.motif = motif; self.domaines = domaines; self.dureeMinutes = dureeMinutes; self.nomsVisibles = nomsVisibles
        self.sujet = sujet; self.etat = etat; self.finLe = finLe; self.consultations = consultations
    }
}

public struct UrgenceSupport: Decodable, Equatable, Sendable {
    public let intervenant: String?
    public let motif: String?
    public let le: String?
}

public struct VueSupport: Decodable, Equatable, Sendable {
    public let demandes: [DemandeSupport]?
    public let autorisations: [AutorisationSupport]?
    public let urgences: [UrgenceSupport]?
    public let peutAutoriser: Bool?
    public init(demandes: [DemandeSupport]? = nil, autorisations: [AutorisationSupport]? = nil, urgences: [UrgenceSupport]? = nil, peutAutoriser: Bool? = false) {
        self.demandes = demandes; self.autorisations = autorisations; self.urgences = urgences; self.peutAutoriser = peutAutoriser
    }
}

public struct OuvrirDemandeSupport: Encodable, Equatable, Sendable {
    public let categorie: String
    public let gravite: String
    public let objet: String
    public let texte: String
    public let ecranCode: String
    public init(categorie: String, gravite: String, objet: String, texte: String, ecranCode: String = "mobile") {
        self.categorie = categorie; self.gravite = gravite; self.objet = objet; self.texte = texte; self.ecranCode = ecranCode
    }
}

/// `motDePasse` : mot de passe actuel, ou preuve rendue par la passkey. Jamais journalisé.
public struct DeciderAutorisationSupport: Encodable, Equatable, Sendable, CustomStringConvertible {
    public let accorder: Bool
    public let motDePasse: String?
    public init(accorder: Bool, motDePasse: String? = nil) { self.accorder = accorder; self.motDePasse = motDePasse }
    public var description: String { "DeciderAutorisationSupport(accorder: \(accorder))" }
}

struct PreuveConfirmation: Decodable, Sendable {
    let preuve: String
}

public extension Module {
    static let support = Module(id: "support", titre: "Support ScolIA", ordre: 217, symbole: "person.badge.key")
}

public enum Support {
    public static let declaration = DeclarationModule(.support) { c in c.profil == .personnel && c.a("support.demander") }

    public static let objetMax = 120
    public static let texteMax = 2000
    public static let promesse = "L'équipe ScolIA ne voit aucune donnée sans l'accord de la direction. La santé et le suivi ne s'ouvrent jamais."
    public static let sansNom = "N'écrivez aucun nom d'élève : l'équipe demandera l'accès s'il lui en faut un."
    public static let accorde = "Accès accordé. Vous pouvez le couper à tout instant."
    public static let refuse = "Accès refusé."
    public static let coupe = "Accès coupé."

    public static let categories: [(code: String, libelle: String)] = [
        ("panne", "Quelque chose ne marche pas"), ("usage", "Comment faire ?"), ("donnees", "Une donnée est fausse"),
        ("compte", "Comptes et connexion"), ("facture", "Contrat et facture"), ("autre", "Autre"),
    ]
    public static let gravites: [(code: String, libelle: String)] = [
        ("bloquant", "Bloquant : le travail est arrêté"), ("genant", "Gênant : on peut continuer"), ("question", "Question"),
    ]

    public static func etat(_ e: String?) -> String {
        switch e {
        case "ouverte": return "Ouverte"
        case "prise": return "Prise en charge"
        case "attente": return "Attend votre réponse"
        case "resolue": return "Résolue"
        case "close": return "Close"
        default: return "Autre"
        }
    }

    public static func domaine(_ d: String?) -> String {
        switch d {
        case "comptes": return "Comptes et connexions"
        case "structure": return "Classes et élèves inscrits"
        case "absences": return "Appel et absences"
        case "notes": return "Évaluations (sans les notes)"
        case "facturation": return "Factures (sans les coordonnées bancaires)"
        default: return "Autre"
        }
    }

    public static func etatAutorisation(_ a: AutorisationSupport) -> String {
        switch a.etat {
        case "demandee": return "Attend votre décision"
        case "accordee": return "En cours" + (a.finLe.map { ", se ferme le \(ParlerQuelquun.dateHeure($0))" } ?? "")
        case "terminee": return "Terminé"
        case "refusee": return "Refusé"
        case "revoquee": return "Coupé"
        default: return "Autre"
        }
    }

    public static func duree(_ minutes: Int) -> String {
        if minutes < 60 { return "\(minutes) minutes" }
        let (h, m) = (minutes / 60, minutes % 60)
        if m == 0 { return h == 1 ? "1 heure" : "\(h) heures" }
        return "\(h) h \(m < 10 ? "0" : "")\(m)"
    }

    /// Ce que la direction accorde : quoi, sur qui, avec ou sans les noms, combien de temps.
    public static func portee(_ a: AutorisationSupport) -> [String] {
        [
            "Ce qui s'ouvre, en lecture seule : \((a.domaines ?? []).map { domaine($0) }.joined(separator: ", "))",
            a.sujet.map { "Limité à : \($0)" } ?? "Pour tout l'établissement",
            (a.nomsVisibles ?? false) ? "Les noms sont visibles" : "Les noms sont masqués",
            "Pendant \(duree(a.dureeMinutes ?? 0)) au plus",
        ]
    }

    /// Ce qui attend une réponse, puis ce qui est ouvert, puis l'historique (dans l'ordre du serveur).
    public static func trier(_ l: [AutorisationSupport]) -> [AutorisationSupport] {
        l.filter { $0.etat == "demandee" } + l.filter { $0.etat == "accordee" } + l.filter { $0.etat != "demandee" && $0.etat != "accordee" }
    }

    public static func aDecider(_ v: VueSupport) -> Int {
        (v.peutAutoriser ?? false) ? (v.autorisations ?? []).filter { $0.etat == "demandee" }.count : 0
    }

    public static func rapport(_ a: AutorisationSupport) -> [String] {
        (a.consultations ?? []).map { c in
            let n = c.lignes ?? 0
            return "\(ParlerQuelquun.dateHeure(c.le ?? "")) : \(domaine(c.domaine)), \(n) ligne\(n > 1 ? "s" : "")" + ((c.nomsVisibles ?? false) ? ", noms visibles" : "")
        }
    }

    public static func ouverte(_ d: DemandeSupport) -> Bool { d.etat != "close" }

    public static func valide(_ objet: String, _ texte: String) -> Bool {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return (3...objetMax).contains(o.count) && !t.isEmpty && t.count <= texteMax
    }
}

public extension ApiClient {
    func support() async throws -> VueSupport { try await get("/support") }

    /// Rend le numéro de la demande.
    func ouvrirDemandeSupport(_ corps: OuvrirDemandeSupport, cle: String? = nil) async throws -> Int {
        let d = try await envoyer("POST", "/support", corps: try Self.encodeur.encode(corps), cle: cle)
        guard let n = Int(String(decoding: d, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)) else { throw ErreurApi.format }
        return n
    }

    func ecrireDemandeSupport(_ id: String, _ texte: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/support/\(seg(id))/messages", corps: try Self.encodeur.encode(["texte": texte]), cle: cle)
    }

    /// `close`, ou `ouverte` pour rouvrir.
    func changerDemandeSupport(_ id: String, _ etat: String) async throws {
        _ = try await envoyer("PUT", "/support/\(seg(id))", corps: try Self.encodeur.encode(["etat": etat]))
    }

    func deciderAutorisationSupport(_ id: String, _ corps: DeciderAutorisationSupport) async throws {
        _ = try await envoyer("PUT", "/support/autorisations/\(seg(id))", corps: try Self.encodeur.encode(corps))
    }

    func couperAutorisationSupport(_ id: String) async throws { _ = try await envoyer("DELETE", "/support/autorisations/\(seg(id))", corps: nil) }

    /// Passkey redemandée à la place du mot de passe : la preuve sert une fois, cinq minutes au plus.
    func confirmerParPasskey(_ passkey: AuthentificateurPasskey, rpId: String) async throws -> String {
        let defi: PasskeyChallenge = try decoder(try await envoyer("POST", "/auth/passkey/confirmer/start", corps: Data("{}".utf8)), brut: true)
        let demande = try PasskeyPont.demandeConnexion(defi.options, rpIdAttendu: rpId)
        let assertion = try await passkey.signer(demande)
        let corps = try JSONSerialization.data(withJSONObject: ["token": defi.token, "credential": PasskeyPont.assertionPourServeur(assertion)] as [String: Any])
        let p: PreuveConfirmation = try decoder(try await envoyer("POST", "/auth/passkey/confirmer/finish", corps: corps))
        return p.preuve
    }
}
