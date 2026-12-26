import Foundation

// « Mes coordonnées » (socle 4, lot A2), miroir de `MesCoordonnees.kt` : la personne tient elle-même à jour ses coordonnées
// (e-mail, téléphones, adresse) : lire, ajouter, remplacer, choisir les usages, retirer. Sources : `ent-types/src/dossier.rs` ;
// routes `/dossier/moi/coordonnees*`. Le serveur décide de tout (normalisation E.164, vérification de possession, droits,
// historique). Jamais gardé hors ligne. La vérification par code et l'historique restent sur le web.

public struct Coordonnee: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let type_: String
    public let valeur: String
    public let libelle: String?
    public let usages: [String]
    public let principal: Bool
    public let verifieeLe: String?
    public let aVerifier: Bool
    public let du: String
    public let au: String?
    public init(id: String, type_: String, valeur: String, libelle: String? = nil, usages: [String] = [], principal: Bool = false,
                verifieeLe: String? = nil, aVerifier: Bool = false, du: String = "", au: String? = nil) {
        self.id = id; self.type_ = type_; self.valeur = valeur; self.libelle = libelle; self.usages = usages
        self.principal = principal; self.verifieeLe = verifieeLe; self.aVerifier = aVerifier; self.du = du; self.au = au
    }
}

public struct CoordonneesLues: Decodable, Equatable, Sendable {
    public let coordonnees: [Coordonnee]
    public let adressesMasquees: Bool
}

public struct CoordonneeSaisie: Encodable, Equatable, Sendable {
    public let type_: String
    public let valeur: String
    public let libelle: String?
    public let usages: [String]
    public init(type_: String, valeur: String, libelle: String? = nil, usages: [String] = []) {
        self.type_ = type_; self.valeur = valeur; self.libelle = libelle; self.usages = usages
    }
}

public struct CoordonneeRemplacement: Encodable, Equatable, Sendable {
    public let valeur: String
    public let nature: String
    public init(valeur: String, nature: String = "remplacement") { self.valeur = valeur; self.nature = nature }
}

public struct CoordonneeUsages: Encodable, Equatable, Sendable {
    public let usages: [String]
    public let principal: Bool
    public init(usages: [String], principal: Bool = false) { self.usages = usages; self.principal = principal }
}

public extension Module {
    static let mesCoordonnees = Module(id: "mesCoordonnees", titre: "Mes coordonnées", ordre: 151, symbole: "person.text.rectangle")
}

public extension ApiClient {
    func mesCoordonnees() async throws -> CoordonneesLues { try await get("/dossier/moi/coordonnees") }

    func ajouterCoordonnee(_ corps: CoordonneeSaisie, cle: String? = nil) async throws -> Coordonnee {
        try decoder(try await envoyer("POST", "/dossier/moi/coordonnees", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func remplacerCoordonnee(_ id: String, _ corps: CoordonneeRemplacement, cle: String? = nil) async throws -> Coordonnee {
        try decoder(try await envoyer("PUT", "/dossier/moi/coordonnees/\(seg(id))", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func usagesCoordonnee(_ id: String, _ corps: CoordonneeUsages, cle: String? = nil) async throws -> Coordonnee {
        try decoder(try await envoyer("POST", "/dossier/moi/coordonnees/\(seg(id))/usages", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func retirerCoordonnee(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/dossier/moi/coordonnees/\(seg(id))/retirer", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum MesCoordonnees {
    /// Famille et élève : le serveur refuse l'élève mineur ; le personnel les tient sur le web.
    public static let declaration = DeclarationModule(.mesCoordonnees) { $0.profil == .famille || $0.profil == .eleve }

    public static let valeurMax = 200
    public static let libelleMax = 80

    public static let types: [(code: String, libelle: String)] = [
        ("email", "Adresse e-mail"), ("mobile", "Téléphone mobile"), ("fixe", "Téléphone fixe"),
        ("professionnel", "Téléphone professionnel"), ("adresse", "Adresse postale"),
    ]

    public static let usages: [(code: String, libelle: String)] = [
        ("notifications", "Recevoir les notifications"), ("urgence", "Me joindre en cas d'urgence"), ("facturation", "Facturation"),
    ]

    public static let ajoutee = "La coordonnée est ajoutée."
    public static let remplacee = "La coordonnée est remplacée."
    public static let usagesEnregistres = "Les usages sont enregistrés."
    public static let retiree = "La coordonnée est retirée."
    public static let aucune = "Aucune coordonnée enregistrée."
    public static let mentionWeb = "La vérification par code et l'historique des changements se font sur le web."

    public static func libelleType(_ t: String) -> String { types.first { $0.code == t }?.libelle ?? "Autre coordonnée" }

    public static func libelleUsage(_ u: String) -> String {
        u == "connexion" ? "Connexion à mon compte" : (usages.first { $0.code == u }?.libelle ?? "Usage inconnu")
    }

    public static func libelleVerification(_ c: Coordonnee) -> String {
        if c.aVerifier { return "À vérifier : la valeur n'a pas pu être contrôlée" }
        return c.verifieeLe != nil ? "Vérifiée" : "Déclarée, non vérifiée"
    }

    /// Les coordonnées en vigueur (sans date de fin), par type, les principales d'abord.
    public static func enVigueur(_ l: [Coordonnee]) -> [Coordonnee] {
        l.filter { $0.au == nil }.sorted { a, b in
            if a.type_ != b.type_ { return a.type_ < b.type_ }
            if a.principal != b.principal { return a.principal }
            if a.du != b.du { return a.du < b.du }
            return a.id < b.id
        }
    }

    /// Valeur nettoyée, ou `nil` si vide ou trop longue (le serveur reste juge du format).
    public static func valeur(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= valeurMax ? t : nil
    }

    public static func libelleValide(_ texte: String) -> Bool { texte.trimmingCharacters(in: .whitespacesAndNewlines).count <= libelleMax }

    public static func saisie(type: String, valeur: String, libelle: String, usages choisis: [String]) -> CoordonneeSaisie? {
        guard types.contains(where: { $0.code == type }), libelleValide(libelle), let v = Self.valeur(valeur) else { return nil }
        let l = libelle.trimmingCharacters(in: .whitespacesAndNewlines)
        return CoordonneeSaisie(type_: type, valeur: v, libelle: l.isEmpty ? nil : l, usages: choisis.filter { u in usages.contains { $0.code == u } })
    }

    /// Usages modifiables : `connexion` est celui du compte, jamais renvoyé par l'appli.
    public static func usagesModifiables(_ c: Coordonnee) -> [String] { c.usages.filter { u in usages.contains { $0.code == u } } }

    public static func basculer(_ choisis: [String], _ usage: String) -> [String] {
        choisis.contains(usage) ? choisis.filter { $0 != usage } : choisis + [usage]
    }

    public static func intention(_ verbe: String, _ cle: String) -> String { "mes-coordonnees-\(verbe):\(cle)" }

    // Toute la saisie fait partie de l'intention : la corriger après un échec réseau est un autre geste (autre clé).
    public static func intentionAjouter(_ s: CoordonneeSaisie) -> String {
        intention("ajouter", [s.type_, s.valeur, s.libelle ?? "", s.usages.sorted().joined(separator: ",")].joined(separator: "\u{1F}"))
    }

    public static func familleRemplacer(_ id: String) -> String { intention("remplacer", "\(id):") }
    public static func intentionRemplacer(_ id: String, _ r: CoordonneeRemplacement) -> String { familleRemplacer(id) + r.nature + "\u{1F}" + r.valeur }
    public static func familleUsages(_ id: String) -> String { intention("usages", "\(id):") }
    public static func intentionUsages(_ id: String, _ u: CoordonneeUsages) -> String {
        familleUsages(id) + u.usages.sorted().joined(separator: ",") + "\u{1F}\(u.principal)"
    }
}
