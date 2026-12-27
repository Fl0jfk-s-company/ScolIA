import Foundation

// MARK: Famille : procurations temporaires (socle 4, lot A5). Miroir de `Procurations.kt`.
// Le titulaire demande, le secrétariat valide ; la révocation est immédiate. Jamais gardé sur le téléphone.

public struct ProcurationDemande: Codable, Equatable, Hashable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let telephone: String?
    public let relation: String
    public let du: String
    public let au: String
    public let droits: [String]
    public init(eleveId: String, nom: String, prenom: String, telephone: String?, relation: String, du: String, au: String, droits: [String]) {
        self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.telephone = telephone
        self.relation = relation; self.du = du; self.au = au; self.droits = droits
    }
}

/// `GET /famille/procurations`. `statut` : `demandee`, `active`, `refusee`, `revoquee`, `terminee`.
public struct Procuration: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveNom: String
    public let nom: String
    public let prenom: String
    public let telephone: String?
    public let relation: String
    public let du: String
    public let au: String
    public let droits: [String]
    public let statut: String
    public let refusMotif: String?
    public let creeLe: String
}

/// Saisie brute ; les dates sont en `jj/mm/aaaa`.
public struct SaisieProcuration: Equatable, Sendable {
    public var prenom = ""
    public var nom = ""
    public var telephone = ""
    public var relation = ""
    public var du = ""
    public var au = ""
    public var droits: Set<String> = []
    public init() {}
}

public extension Module {
    static let procurations = Module(id: "procurations", titre: "Procurations", ordre: 103, symbole: "person.badge.clock")
}

public enum Procurations {
    /// Famille seulement ; le serveur exige un titulaire de l'autorité parentale.
    public static let declaration = DeclarationModule(.procurations) { c in c.profil == .famille }

    private static let tous = ["remise", "recevoir_urgences", "justifier_absence", "signer_quotidien"]

    public static func droitsProposables(peutAutoriserSorties: Bool) -> [String] { tous.filter { $0 != "remise" || peutAutoriserSorties } }

    public static func libelleDroit(_ d: String) -> String {
        switch d {
        case "remise": return "Venir chercher l'enfant"
        case "recevoir_urgences": return "Être appelée en cas d'urgence"
        case "justifier_absence": return "Justifier une absence"
        case "signer_quotidien": return "Signer les autorisations courantes"
        default: return "Autre"
        }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "demandee": return "En attente de validation"
        case "active": return "Validée"
        case "refusee": return "Refusée"
        case "revoquee": return "Retirée"
        case "terminee": return "Terminée"
        default: return s
        }
    }

    public static func revocable(_ p: Procuration) -> Bool { p.statut == "demandee" || p.statut == "active" }

    private static func net(_ v: String) -> String { v.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// `aaaa-mm-jj` augmenté de trois mois (jour ramené à la fin du mois si besoin, comme le serveur).
    private static func plusTroisMois(_ iso: String) -> String {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        let p = iso.split(separator: "-").compactMap { Int($0) }
        guard p.count == 3, let d = cal.date(from: DateComponents(year: p[0], month: p[1], day: p[2])),
              let f = cal.date(byAdding: .month, value: 3, to: d) else { return iso }
        let c = cal.dateComponents([.year, .month, .day], from: f)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }

    /// Message de saisie, ou `nil`. `aujourdhui` en `aaaa-mm-jj`. Le serveur revérifie tout.
    public static func erreur(_ s: SaisieProcuration, aujourdhui: String) -> String? {
        if net(s.prenom).isEmpty || net(s.nom).isEmpty || net(s.relation).isEmpty { return "Indiquez le prénom, le nom et le lien avec l'enfant." }
        if net(s.relation).count > 60 { return "Le lien avec l'enfant : 60 caractères au plus." }
        guard let du = Formulaires.dateIso(s.du), let au = Formulaires.dateIso(s.au) else { return "Les deux dates sont obligatoires (jj/mm/aaaa)." }
        if du < aujourdhui { return "La date de début est passée." }
        if au < du { return "La date de fin précède la date de début." }
        if au > plusTroisMois(du) { return "Trois mois au plus." }
        if s.droits.isEmpty { return "Cochez au moins un droit." }
        return nil
    }

    public static func corps(eleveId: String, _ s: SaisieProcuration, aujourdhui: String) -> ProcurationDemande? {
        guard erreur(s, aujourdhui: aujourdhui) == nil, let du = Formulaires.dateIso(s.du), let au = Formulaires.dateIso(s.au) else { return nil }
        return ProcurationDemande(eleveId: eleveId, nom: net(s.nom), prenom: net(s.prenom),
                                  telephone: net(s.telephone).isEmpty ? nil : net(s.telephone), relation: net(s.relation),
                                  du: du, au: au, droits: tous.filter { s.droits.contains($0) })
    }

    public static func intention(_ b: ProcurationDemande) -> String { "procuration:\(b.hashValue)" }
}

public extension ApiClient {
    func mesProcurations() async throws -> [Procuration] { try await get("/famille/procurations") }

    /// 201 sans corps.
    func demanderProcuration(_ corps: ProcurationDemande, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/famille/procurations", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    /// 204 : effet immédiat.
    func revoquerProcuration(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/famille/procurations/\(seg(id))/revoquer", corps: nil, cle: cle)
    }
}
