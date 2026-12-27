import Foundation

/// Annuaire interne et « Mon service » (personnels, socle 6, lot P12) : logique d'écran pure, miroir d'`Annuaire.kt`.
/// Le serveur décide de tout (droit `personnels.annuaire`, états visibles, jamais de téléphone) ; ici on prépare la
/// recherche et on dit les heures en clair.
public extension Module {
    static let annuaire = Module(id: "annuaire", titre: "Annuaire", ordre: 133, symbole: "person.text.rectangle")
    static let monService = Module(id: "monService", titre: "Mon service", ordre: 134, symbole: "clock")
}

public enum Annuaire {
    /// Annuaire interne des collègues (droit `personnels.annuaire`).
    public static let declaration = DeclarationModule(.annuaire) { c in c.profil == .personnel && c.a("personnels.annuaire") }

    /// Mes services et mes heures : l'enseignant (portée « mes classes / mes groupes »).
    public static let declarationService = DeclarationModule(.monService) { c in c.profil == .personnel && c.enseigne }

    public static let rechercheMax = 100
    public static let limite = 50

    /// Recherche telle que le serveur la recevra : une ligne, caractères de contrôle changés en espace, bornée.
    public static func recherche(_ saisie: String) -> String {
        var sortie = String.UnicodeScalarView()
        for u in saisie.unicodeScalars { sortie.append(u.properties.generalCategory == .control ? " " : u) }
        let net = String(sortie).trimmingCharacters(in: .whitespacesAndNewlines)
        return String(net.unicodeScalars.prefix(rechercheMax).map { Character($0) })
    }

    /// Une ligne d'annuaire : le nom, la fonction ; un agent qui n'est pas en poste est dit.
    public static func ligne(_ a: AgentResume) -> String {
        var p = [a.nomAffiche]
        if let f = a.fonctionLibelle, !f.trimmingCharacters(in: .whitespaces).isEmpty { p.append(f) }
        switch a.etat {
        case "prevu": p.append("arrivée prévue")
        case "suspendu": p.append("accès suspendu")
        case "parti": p.append("parti")
        default: break
        }
        return p.joined(separator: " · ")
    }

    /// Heures en clair : `3 h`, `1,5 h`.
    public static func heures(_ h: Double) -> String {
        if h.truncatingRemainder(dividingBy: 1) == 0 { return "\(Int(h)) h" }
        var t = String(format: "%.2f", h).replacingOccurrences(of: ".", with: ",")
        while t.hasSuffix("0") { t.removeLast() }
        return "\(t) h"
    }

    private static func jour(_ iso: String?) -> String? {
        guard let iso, iso.count >= 10 else { return nil }
        let p = iso.prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : nil
    }

    /// Une ligne de service : `Mathématiques · 3 h par semaine · du 01/09/2026 au 04/07/2027`.
    public static func ligneService(_ s: ServiceAgent) -> String {
        var p = [s.matiereLibelle.isEmpty ? "Service" : s.matiereLibelle]
        if let h = s.heuresHebdo { p.append("\(heures(h)) par semaine") } else if let h = s.heuresAnnuelles { p.append("\(heures(h)) par an") }
        switch (jour(s.du), jour(s.au)) {
        case let (d?, a?): p.append("du \(d) au \(a)")
        case let (d?, nil): p.append("depuis le \(d)")
        case let (nil, a?): p.append("jusqu'au \(a)")
        default: break
        }
        if s.vacant { p.append("sans intervenant") }
        return p.joined(separator: " · ")
    }

    /// Heures attribuées et dues : `18 h attribuées sur 18 h dues`, ou sans la part due si elle n'est pas renseignée.
    public static func bilanHeures(_ m: MesServices) -> String {
        if let d = m.heuresDues { return "\(heures(m.heuresAttribuees)) attribuées sur \(heures(d)) dues" }
        return "\(heures(m.heuresAttribuees)) attribuées"
    }

    public static func libelleAlerte(_ code: String) -> String {
        switch code {
        case "hors_engagement": return "Un service dépasse votre engagement."
        case "heures_depassees": return "Vous avez plus d'heures attribuées que d'heures dues."
        case "doublon_probable": return "Deux services se ressemblent : à vérifier avec la direction."
        case "vacant": return "Un service n'a pas d'intervenant."
        default: return "Point à vérifier avec la direction."
        }
    }
}

// MARK: Annuaire et mon service (personnels, socle 6, lot P12)
// Source : `ent-types/src/personnels.rs` (`AgentResumeDto`) et `personnels_services.rs` (`MesServicesDto`, `ServiceDto`).

/// Une ligne de l'annuaire interne : jamais de téléphone ; l'e-mail est réservé à l'annuaire interne.
public struct AgentResume: Codable, Identifiable, Equatable, Sendable {
    public let agentId: String
    public let nomAffiche: String
    public let fonctionLibelle: String?
    /// `prevu`, `actif`, `suspendu`, `parti`.
    public let etat: String
    public let email: String?
    /// Compte rattaché : sert seulement à demander si la personne est là.
    public let userId: String?
    public let identiteRestreinte: Bool
    public var id: String { agentId }

    public init(agentId: String, nomAffiche: String, fonctionLibelle: String? = nil, etat: String = "actif", email: String? = nil, userId: String? = nil, identiteRestreinte: Bool = false) {
        self.agentId = agentId
        self.nomAffiche = nomAffiche
        self.fonctionLibelle = fonctionLibelle
        self.etat = etat
        self.email = email
        self.userId = userId
        self.identiteRestreinte = identiteRestreinte
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        agentId = try c.decode(String.self, forKey: .agentId)
        nomAffiche = try c.decode(String.self, forKey: .nomAffiche)
        fonctionLibelle = try c.decodeIfPresent(String.self, forKey: .fonctionLibelle)
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? "actif"
        email = try c.decodeIfPresent(String.self, forKey: .email)
        userId = try c.decodeIfPresent(String.self, forKey: .userId)
        identiteRestreinte = try c.decodeIfPresent(Bool.self, forKey: .identiteRestreinte) ?? false
    }
}

/// Un service de l'agent connecté (matière, modalité, volume horaire).
public struct ServiceAgent: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let matiereLibelle: String
    public let modalite: String
    public let code: String?
    public let heuresHebdo: Double?
    public let heuresAnnuelles: Double?
    public let du: String?
    public let au: String?
    public let etat: String
    public let vacant: Bool

    public init(id: String, matiereLibelle: String = "", modalite: String = "", code: String? = nil, heuresHebdo: Double? = nil,
                heuresAnnuelles: Double? = nil, du: String? = nil, au: String? = nil, etat: String = "", vacant: Bool = false) {
        self.id = id
        self.matiereLibelle = matiereLibelle
        self.modalite = modalite
        self.code = code
        self.heuresHebdo = heuresHebdo
        self.heuresAnnuelles = heuresAnnuelles
        self.du = du
        self.au = au
        self.etat = etat
        self.vacant = vacant
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        matiereLibelle = try c.decodeIfPresent(String.self, forKey: .matiereLibelle) ?? ""
        modalite = try c.decodeIfPresent(String.self, forKey: .modalite) ?? ""
        code = try c.decodeIfPresent(String.self, forKey: .code)
        heuresHebdo = try c.decodeIfPresent(Double.self, forKey: .heuresHebdo)
        heuresAnnuelles = try c.decodeIfPresent(Double.self, forKey: .heuresAnnuelles)
        du = try c.decodeIfPresent(String.self, forKey: .du)
        au = try c.decodeIfPresent(String.self, forKey: .au)
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
        vacant = try c.decodeIfPresent(Bool.self, forKey: .vacant) ?? false
    }
}

/// Alerte de cohérence : jamais bloquante.
public struct AlerteService: Codable, Equatable, Sendable {
    public let code: String
    public init(code: String) { self.code = code }
}

/// `GET /personnels/moi/services` : mes services, mes heures attribuées et dues.
public struct MesServices: Codable, Equatable, Sendable {
    public let le: String
    public let services: [ServiceAgent]
    public let heuresAttribuees: Double
    public let heuresDues: Double?
    public let alertes: [AlerteService]

    public init(le: String, services: [ServiceAgent] = [], heuresAttribuees: Double = 0, heuresDues: Double? = nil, alertes: [AlerteService] = []) {
        self.le = le
        self.services = services
        self.heuresAttribuees = heuresAttribuees
        self.heuresDues = heuresDues
        self.alertes = alertes
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        le = try c.decode(String.self, forKey: .le)
        services = try c.decodeIfPresent([ServiceAgent].self, forKey: .services) ?? []
        heuresAttribuees = try c.decodeIfPresent(Double.self, forKey: .heuresAttribuees) ?? 0
        heuresDues = try c.decodeIfPresent(Double.self, forKey: .heuresDues)
        alertes = try c.decodeIfPresent([AlerteService].self, forKey: .alertes) ?? []
    }
}

public extension ApiClient {
    // MARK: Annuaire et mon service (personnels, socle 6, lot P12)

    /// Annuaire interne des agents en poste (`personnels.annuaire`) ; `recherche` : nom ou fonction.
    func annuaire(recherche: String, limite: Int = 50) async throws -> [AgentResume] {
        try await get("/personnels/annuaire?q=\(q(recherche))&limite=\(limite)")
    }

    /// Mes services de l'année, mes heures attribuées et dues (portée « moi » : tout le personnel).
    func mesServices() async throws -> MesServices { try await get("/personnels/moi/services") }
}

/// `GET /edt/maintenant/professeurs/{id}`.
public struct PresenceProfesseur: Codable, Equatable, Sendable {
    public let present: Bool
    public init(present: Bool) { self.present = present }
}

public extension Annuaire {
    /// « Est-il là ? » se demande pour un collègue en poste qui a un compte, avec le droit `edt.maintenant_lire`.
    static func presenceDemandable(_ a: AgentResume, espace: Espace) -> Bool { espace.presence && a.userId != nil && a.etat == "actif" }

    /// Le serveur ne dit que « entre son premier et son dernier cours » : jamais où est la personne.
    static func phrasePresence(_ p: PresenceProfesseur) -> String {
        p.present ? "Présence prévue en ce moment, d'après l'emploi du temps." : "Pas de cours prévu en ce moment."
    }
}

public extension ApiClient {
    /// Présence prévue d'un collègue en ce moment (`edt.maintenant_lire` : direction, vie scolaire, accueil).
    func presenceMaintenant(_ userId: String) async throws -> PresenceProfesseur { try await get("/edt/maintenant/professeurs/\(seg(userId))") }
}
