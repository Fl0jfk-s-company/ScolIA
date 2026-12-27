import Foundation

// « Aujourd'hui » et « Mon accueil » (socle 29, P8 à P16), miroir de `Portail.kt`. Routes `/portail/*` et `/retours`. La page est
// composée et traduite par le serveur, sous les droits de la personne. Gardée protégée 24 h au plus (heure affichée), effacée à la
// déconnexion et à la révocation. Rappels et réglages : jamais en cache.

public struct LienAccueil: Decodable, Equatable, Sendable {
    public let libelle: String?
    public let lien: String?
}

public struct LigneAccueil: Decodable, Equatable, Sendable {
    public let libelle: String?
    public let detail: String?
    public let ton: String?
}

public struct TuileAccueil: Decodable, Equatable, Sendable, Identifiable {
    public let code: String
    public let titre: String?
    public let etat: String?
    public let principal: String?
    public let nombre: Int?
    public let lignes: [LigneAccueil]?
    public var id: String { code }
}

public struct BandeauAccueil: Decodable, Equatable, Sendable, Identifiable {
    public let code: String
    public let gravite: String?
    public let texte: String?
    public var id: String { code }
}

public struct AlerteAccueil: Decodable, Equatable, Sendable {
    public let consigne: String?
}

public struct PageAujourdhui: Decodable, Equatable, Sendable {
    public let jour: String?
    public let tuiles: [TuileAccueil]?
    public let bandeaux: [BandeauAccueil]?
    public let bandeauxReplies: [BandeauAccueil]?
    public let alerte: AlerteAccueil?
    public let liens: [LienAccueil]?
    public let modeDiscret: Bool?
    public let langue: String?
}

public struct PhraseTraduite: Decodable, Equatable, Sendable {
    public let fr: String
    public let traduction: String
    public init(fr: String, traduction: String) { self.fr = fr; self.traduction = traduction }
}

public struct Dictionnaire: Decodable, Equatable, Sendable {
    public let langue: String
    public let droiteAGauche: Bool?
    public let phrases: [PhraseTraduite]?
    public init(langue: String, droiteAGauche: Bool? = false, phrases: [PhraseTraduite]? = []) {
        self.langue = langue; self.droiteAGauche = droiteAGauche; self.phrases = phrases
    }
}

public struct LanguePortail: Decodable, Equatable, Sendable, Identifiable {
    public let code: String
    public let nom: String?
    public var id: String { code }
}

public struct PreferencesPortail: Decodable, Equatable, Sendable {
    public let modeDiscret: Bool?
    public let langue: String?
    public let langues: [LanguePortail]?
    public let iaExclue: Bool?
    public let mesureRefusee: Bool?
}

/// Un champ absent ne change rien : l'ordre des tuiles se règle sur le web.
public struct ReglerPortail: Encodable, Equatable, Sendable {
    public let modeDiscret: Bool?
    public let langue: String?
    public let iaExclue: Bool?
    public let mesureRefusee: Bool?
    public init(modeDiscret: Bool? = nil, langue: String? = nil, iaExclue: Bool? = nil, mesureRefusee: Bool? = nil) {
        self.modeDiscret = modeDiscret; self.langue = langue; self.iaExclue = iaExclue; self.mesureRefusee = mesureRefusee
    }
}

public struct RappelPersonnel: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let texte: String?
    public let echeanceLe: String?
    public let eleveId: String?
    public let eleve: String?
    public let fait: Bool?
    public let enRetard: Bool?
    public init(id: String, texte: String?, echeanceLe: String? = nil, eleveId: String? = nil, eleve: String? = nil, fait: Bool? = false, enRetard: Bool? = false) {
        self.id = id; self.texte = texte; self.echeanceLe = echeanceLe; self.eleveId = eleveId; self.eleve = eleve
        self.fait = fait; self.enRetard = enRetard
    }
}

public struct EcrireRappel: Encodable, Equatable, Sendable {
    public let texte: String
    public let echeanceLe: String?
    public let eleveId: String?
    public let fait: Bool
    public init(texte: String, echeanceLe: String? = nil, eleveId: String? = nil, fait: Bool = false) {
        self.texte = texte; self.echeanceLe = echeanceLe; self.eleveId = eleveId; self.fait = fait
    }
}

public struct RetourUtilisateur: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nature: String?
    public let texte: String?
    public let etat: String?
    public let reponse: String?
}

public struct EnvoyerRetour: Encodable, Equatable, Sendable {
    public let nature: String
    public let ecran: String
    public let texte: String
    public init(nature: String, ecran: String, texte: String) { self.nature = nature; self.ecran = ecran; self.texte = texte }
}

struct CompterEcran: Encodable, Sendable {
    let ecran: String
    let support: String
}

public extension Module {
    static let monAccueil = Module(id: "monAccueil", titre: "Mon accueil", ordre: 154, symbole: "house")
}

public enum Portail {
    /// Tous les profils : chacun règle son accueil et tient ses rappels.
    public static let declaration = DeclarationModule(.monAccueil) { _ in true }

    public static let chemin = "/portail/aujourdhui"
    public static let rappelMax = 140
    public static let mentionAccessibilite = "Accessibilité : non conforme"
    public static let aucunRappel = "Aucun rappel. Notez ici ce que vous voulez retrouver."
    public static let merci = "Merci, votre message est transmis à l'établissement."

    public static let natures: [(code: String, libelle: String)] = [
        ("probleme", "Un problème"), ("idee", "Une idée"), ("accessibilite", "Un défaut d'accessibilité"),
    ]

    /// Le détail ou les seuls nombres, demandé pour cette fois ; `nil` : le réglage de la personne.
    public static func chemin(discret: Bool?) -> String { discret.map { "\(chemin)?discret=\($0)" } ?? chemin }

    public static func principal(_ t: TuileAccueil) -> String {
        t.etat == "indisponible" ? "Indisponible pour le moment." : (t.principal ?? "")
    }

    /// Une tuile sans rien à dire n'encombre pas le téléphone.
    public static func utiles(_ p: PageAujourdhui) -> [TuileAccueil] {
        (p.tuiles ?? []).filter { !principal($0).isEmpty || !($0.lignes ?? []).isEmpty }
    }

    public static func prefixe(_ gravite: String?) -> String {
        switch gravite {
        case "securite": return "Sécurité"
        case "attention": return "Attention"
        default: return "Information"
        }
    }

    public static func boutonDetail(_ discret: Bool) -> String { discret ? "Afficher le détail" : "Masquer le détail" }

    public static func libelleEtatRetour(_ e: String?) -> String {
        switch e {
        case "en_cours": return "En cours"
        case "resolu": return "Résolu"
        case "ecarte": return "Sans suite"
        default: return "Reçu"
        }
    }

    public static func rappelValide(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.count > rappelMax ? nil : t
    }

    /// `AAAA-MM-JJ` → `JJ/MM/AAAA`.
    static func jour(_ iso: String?) -> String? {
        guard let p = iso?.prefix(10).split(separator: "-"), p.count == 3 else { return nil }
        return "\(p[2])/\(p[1])/\(p[0])"
    }

    public static func detailRappel(_ r: RappelPersonnel) -> String {
        [jour(r.echeanceLe).map { (r.enRetard ?? false) ? "En retard depuis le \($0)" : "Pour le \($0)" }, r.eleve]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func basculer(_ r: RappelPersonnel) -> EcrireRappel {
        EcrireRappel(texte: r.texte ?? "", echeanceLe: r.echeanceLe, eleveId: r.eleveId, fait: !(r.fait ?? false))
    }

    /// Titre dans la langue choisie ; une phrase inconnue reste en français.
    public static func traduire(_ d: Dictionnaire?, _ fr: String) -> String {
        d?.phrases?.first { $0.fr == fr }?.traduction ?? fr
    }

    /// Texte du widget : un nombre, jamais un nom.
    public static func texteWidget(_ nombre: Int?) -> String {
        guard let n = nombre else { return "Ouvrez ScolIA pour mettre à jour" }
        switch n {
        case ...0: return "Rien à faire"
        case 1: return "1 chose à faire"
        default: return "\(n) choses à faire"
        }
    }

    // Partage entre l'appli et son widget : un seul nombre, dans le groupe d'applis ; effacé à la déconnexion.
    public static let groupeWidget = "group.fr.scolia.mobile"
    static let cleWidget = "a_faire_nombre"

    public static func ecrireWidget(_ nombre: Int?, dans d: UserDefaults? = UserDefaults(suiteName: groupeWidget)) {
        if let n = nombre { d?.set(n, forKey: cleWidget) } else { d?.removeObject(forKey: cleWidget) }
    }

    public static func lireWidget(dans d: UserDefaults? = UserDefaults(suiteName: groupeWidget)) -> Int? {
        d?.object(forKey: cleWidget) as? Int
    }
}

public extension ApiClient {
    func dictionnairePortail() async throws -> Dictionnaire { try await get("/portail/langue") }
    func accueilAujourdhui() async throws -> PageAujourdhui { try await get(Portail.chemin) }
    func preferencesPortail() async throws -> PreferencesPortail { try await get("/portail/preferences") }

    func reglerPortail(_ corps: ReglerPortail, cle: String? = nil) async throws -> PreferencesPortail {
        try decoder(try await envoyer("PUT", "/portail/preferences", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Compte une ouverture de l'appli : aucun identifiant, le serveur ne garde qu'un nombre par jour (et rien si c'est refusé).
    func mesurerPortail(_ ecran: String) async throws {
        _ = try await envoyer("POST", "/portail/audience", corps: try Self.encodeur.encode(CompterEcran(ecran: ecran, support: "mobile")))
    }

    func mesRappels() async throws -> [RappelPersonnel] { try await get("/portail/rappels") }

    func creerRappel(_ corps: EcrireRappel, cle: String? = nil) async throws -> [RappelPersonnel] {
        try decoder(try await envoyer("POST", "/portail/rappels", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func modifierRappel(_ id: String, _ corps: EcrireRappel, cle: String? = nil) async throws {
        _ = try await envoyer("PUT", "/portail/rappels/\(seg(id))", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func supprimerRappel(_ id: String) async throws { _ = try await envoyer("DELETE", "/portail/rappels/\(seg(id))", corps: nil) }

    func mesRetours() async throws -> [RetourUtilisateur] { try await get("/retours") }

    func envoyerRetour(_ corps: EnvoyerRetour, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/retours", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}
