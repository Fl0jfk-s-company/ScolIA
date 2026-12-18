import Foundation

// MARK: Accueil (socle 14, lot AC7) : registre des visiteurs, arrivée et départ
// Miroir de `Visiteurs.kt`. Sources : `ent-types/src/accueil.rs` (`VisiteSaisieDto`, `VisiteDto`,
// `VisiteursPresentsDto`), `ent-db/src/accueil_ac0.rs` (règles R-AC1 à R-AC5). Le serveur décide de tout (droit
// `accueil.visiteurs`, bornes, heure d'arrivée et de départ : toujours celle du serveur). Relecture du registre, export
// et remise d'un élève restent sur le web (D-003). Noms d'adultes : jamais gardés en cache sur l'appareil.

/// Une visite du registre. Nom et prénom absents une fois la visite anonymisée (6 mois).
public struct VisiteAccueil: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nom: String?
    public let prenom: String?
    public let organisme: String?
    public let motif: String
    public let visiteUserId: String?
    public let serviceVisite: String?
    public let badgeNumero: String?
    public let pieceVerifiee: Bool?
    public let nbAccompagnants: Int?
    public let arriveeLe: String
    public let departLe: String?
    public let anonymisee: Bool?
}

/// `GET /accueil/visites/presents`. Une visite ouverte depuis plus de 18 h n'est plus comptée « sur site » : elle
/// figure dans `departNonEnregistre` (à régulariser par l'accueil, sur le web).
public struct VisiteursPresents: Codable, Sendable {
    public let produiteLe: String
    /// Visiteurs plus accompagnants.
    public let personnes: Int?
    public let visites: [VisiteAccueil]?
    public let departNonEnregistre: [VisiteAccueil]?
}

/// Corps de `POST /accueil/visites`. L'heure d'arrivée est celle du serveur.
public struct ArriveeVisiteurBody: Codable, Equatable, Sendable {
    public let nom: String
    public let prenom: String
    public let organisme: String?
    public let motif: String
    public let serviceVisite: String?
    public let badgeNumero: String?
    public let pieceVerifiee: Bool
    public let nbAccompagnants: Int

    public init(nom: String, prenom: String, organisme: String? = nil, motif: String, serviceVisite: String? = nil, badgeNumero: String? = nil, pieceVerifiee: Bool = false, nbAccompagnants: Int = 0) {
        self.nom = nom
        self.prenom = prenom
        self.organisme = organisme
        self.motif = motif
        self.serviceVisite = serviceVisite
        self.badgeNumero = badgeNumero
        self.pieceVerifiee = pieceVerifiee
        self.nbAccompagnants = nbAccompagnants
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide (mêmes bornes, pour guider).
public extension Module {
    static let visiteurs = Module(id: "visiteurs", titre: "Visiteurs", ordre: 121, symbole: "person.badge.clock")
}

public enum Visiteurs {
    /// L'accueil, le secrétariat, la vie scolaire et la direction tiennent le registre (`accueil.visiteurs`, portée établissement).
    public static let declaration = DeclarationModule(.visiteurs, priorite: 12) { c in
        c.profil == .personnel && c.aEtablissement("accueil.visiteurs")
    }

    public static let nomMax = 100
    public static let organismeMax = 120
    public static let serviceMax = 80
    public static let badgeMax = 20
    public static let accompagnantsMax = 50

    /// Après une erreur de transport l'issue est incertaine : renvoyer sans rien changer rejoue la même clé.
    public static let messageCoupure = "La connexion a échoué : l'arrivée n'est peut-être pas enregistrée. Renvoyez-la sans modifier le formulaire (elle ne sera pas enregistrée deux fois) ou rouvrez la liste des présents pour vérifier."

    public static let motifs = ["rendez_vous", "parent", "candidat_famille", "livraison", "prestataire", "intervenant", "inspection", "officiel", "autre"]

    static func net(_ s: String) -> String {
        var sortie = String.UnicodeScalarView()
        for u in s.unicodeScalars { sortie.append(u.properties.generalCategory == .control ? " " : u) }
        var t = String(sortie).trimmingCharacters(in: .whitespacesAndNewlines)
        while t.contains("  ") { t = t.replacingOccurrences(of: "  ", with: " ") }
        return t
    }

    private static func longueur(_ s: String) -> Int { net(s).unicodeScalars.count }

    public static func erreurNom(_ nom: String) -> String? {
        if longueur(nom) == 0 { return "Indiquez le nom." }
        if longueur(nom) > nomMax { return "Un nom de \(nomMax) caractères au plus." }
        return nil
    }

    public static func erreurPrenom(_ prenom: String) -> String? {
        if longueur(prenom) == 0 { return "Indiquez le prénom." }
        if longueur(prenom) > nomMax { return "Un prénom de \(nomMax) caractères au plus." }
        return nil
    }

    public static func erreurOrganisme(_ organisme: String) -> String? {
        longueur(organisme) > organismeMax ? "Un organisme de \(organismeMax) caractères au plus." : nil
    }

    public static func erreurService(_ service: String) -> String? {
        if longueur(service) == 0 { return "Indiquez la personne ou le service visité." }
        if longueur(service) > serviceMax { return "\(serviceMax) caractères au plus." }
        return nil
    }

    /// Badge : 20 caractères au plus, lettres, chiffres, espace et tiret (comme la contrainte du serveur).
    public static func erreurBadge(_ badge: String) -> String? {
        let t = badge.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return nil }
        let ok = t.unicodeScalars.count <= badgeMax && t.unicodeScalars.allSatisfy { u in
            (u.value >= 0x30 && u.value <= 0x39) || (u.value >= 0x41 && u.value <= 0x5A) || (u.value >= 0x61 && u.value <= 0x7A) || u == " " || u == "-"
        }
        return ok ? nil : "Badge : \(badgeMax) caractères au plus, lettres, chiffres, espace et tiret."
    }

    /// Accompagnants saisis en clair : entier de 0 à 50 (vide = 0), sinon `nil`.
    public static func accompagnants(_ saisie: String) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return 0 }
        guard let n = Int(t), (0...accompagnantsMax).contains(n) else { return nil }
        return n
    }

    public static func erreurAccompagnants(_ saisie: String) -> String? {
        accompagnants(saisie) == nil ? "Un nombre de 0 à \(accompagnantsMax)." : nil
    }

    /// Corps d'une arrivée ; champs facultatifs vides = non envoyés.
    public static func corps(nom: String, prenom: String, organisme: String, motif: String, service: String, badge: String, pieceVue: Bool, accompagnants saisie: String) -> ArriveeVisiteurBody {
        let b = badge.trimmingCharacters(in: .whitespacesAndNewlines)
        return ArriveeVisiteurBody(
            nom: net(nom),
            prenom: net(prenom),
            organisme: net(organisme).isEmpty ? nil : net(organisme),
            motif: motif,
            serviceVisite: net(service).isEmpty ? nil : net(service),
            badgeNumero: b.isEmpty ? nil : b,
            pieceVerifiee: pieceVue,
            nbAccompagnants: accompagnants(saisie) ?? 0
        )
    }

    /// Intention d'écriture : le même contenu, la même intention (clé d'idempotence gardée après un échec incertain).
    public static func intention(_ c: ArriveeVisiteurBody) -> String {
        "visiteur:\(c.nom)\u{1F}\(c.prenom)\u{1F}\(c.organisme ?? "")\u{1F}\(c.motif)\u{1F}\(c.serviceVisite ?? "")\u{1F}\(c.badgeNumero ?? "")\u{1F}\(c.pieceVerifiee)\u{1F}\(c.nbAccompagnants)"
    }

    public static func intentionDepart(_ id: String) -> String { "visiteur-depart:\(id)" }

    /// « Prénom Nom », ou « Visiteur anonymisé » une fois l'identité effacée.
    public static func identite(_ v: VisiteAccueil) -> String {
        if v.anonymisee == true || (v.nom == nil && v.prenom == nil) { return "Visiteur anonymisé" }
        return [v.prenom, v.nom].compactMap { $0 }.joined(separator: " ")
    }

    /// Deuxième ligne : motif, organisme, personne ou service visité, accompagnants, badge.
    public static func detail(_ v: VisiteAccueil) -> String {
        let n = v.nbAccompagnants ?? 0
        return [
            libelleMotif(v.motif),
            v.organisme,
            v.serviceVisite.map { "pour \($0)" },
            n > 0 ? "+\(n) accompagnant\(n > 1 ? "s" : "")" : nil,
            v.badgeNumero.map { "badge \($0)" },
        ].compactMap { $0 }.joined(separator: " · ")
    }

    /// Heure de l'arrivée (`2027-03-01T08:05:00Z` → `08:05`, fuseau de l'appareil par défaut) ; le texte brut si illisible.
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

    public static func libelleMotif(_ m: String) -> String {
        switch m {
        case "rendez_vous": return "Rendez-vous"
        case "parent": return "Parent"
        case "candidat_famille": return "Famille candidate"
        case "livraison": return "Livraison"
        case "prestataire": return "Prestataire"
        case "intervenant": return "Intervenant"
        case "inspection": return "Inspection"
        case "officiel": return "Visite officielle"
        case "autre": return "Autre"
        default: return m
        }
    }
}

// MARK: Appels

public extension ApiClient {
    /// Les visiteurs présents (réponse sans cache côté serveur ; l'appli n'en garde aucune copie).
    func visiteursPresents() async throws -> VisiteursPresents { try await get("/accueil/visites/presents") }

    func enregistrerArrivee(_ corps: ArriveeVisiteurBody, cle: String? = nil) async throws -> VisiteAccueil {
        try decoder(try await envoyer("POST", "/accueil/visites", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Départ à l'heure du serveur ; une seule fois par visite (un second départ est refusé par le serveur).
    func enregistrerDepart(_ id: String, cle: String? = nil) async throws -> VisiteAccueil {
        try decoder(try await envoyer("POST", "/accueil/visites/\(seg(id))/depart", corps: Data("{}".utf8), cle: cle))
    }
}
