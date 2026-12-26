import Foundation

// Mes droits sur mes données, côté famille et élève (socle 27, lot G3a ; RGPD), miroir de `DroitsDonnees.kt`.
// Routes `GET`/`POST /rgpd/mes-demandes`. Le serveur juge la qualité et le lien (refus neutre) ; aucune donnée personnelle n'est
// affichée ici, seulement l'état de la demande. Jamais en cache hors ligne.

public struct SuiviDemandeDroits: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let reference: String
    public let recueLe: String
    public let echeanceEffective: String
    public let etat: String
    public let avancement: String
    public let droits: [String]
    public let prolongeeJusquAu: String?
    public let prolongationMotif: String?
    public let reponseResume: String?

    enum CodingKeys: String, CodingKey {
        case id, reference, recueLe, echeanceEffective, etat, avancement, droits, prolongeeJusquAu, prolongationMotif, reponseResume
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        reference = try c.decode(String.self, forKey: .reference)
        recueLe = try c.decode(String.self, forKey: .recueLe)
        echeanceEffective = try c.decode(String.self, forKey: .echeanceEffective)
        etat = try c.decode(String.self, forKey: .etat)
        avancement = try c.decodeIfPresent(String.self, forKey: .avancement) ?? ""
        droits = try c.decodeIfPresent([String].self, forKey: .droits) ?? []
        prolongeeJusquAu = try c.decodeIfPresent(String.self, forKey: .prolongeeJusquAu)
        prolongationMotif = try c.decodeIfPresent(String.self, forKey: .prolongationMotif)
        reponseResume = try c.decodeIfPresent(String.self, forKey: .reponseResume)
    }

    public init(id: String, reference: String, recueLe: String, echeanceEffective: String, etat: String, avancement: String = "",
                droits: [String] = [], prolongeeJusquAu: String? = nil, prolongationMotif: String? = nil, reponseResume: String? = nil) {
        self.id = id; self.reference = reference; self.recueLe = recueLe; self.echeanceEffective = echeanceEffective; self.etat = etat
        self.avancement = avancement; self.droits = droits; self.prolongeeJusquAu = prolongeeJusquAu
        self.prolongationMotif = prolongationMotif; self.reponseResume = reponseResume
    }
}

public struct DepotDroitsCorps: Encodable, Equatable, Sendable {
    public let qualite: String
    public let sujetType: String
    public let sujetId: String?
    public let droits: [String]
    public let perimetreTexte: String?
    public init(qualite: String, sujetType: String, sujetId: String? = nil, droits: [String], perimetreTexte: String? = nil) {
        self.qualite = qualite; self.sujetType = sujetType; self.sujetId = sujetId; self.droits = droits; self.perimetreTexte = perimetreTexte
    }
}

/// Réponse au dépôt : l'appli n'en garde que la référence.
public struct DemandeDeposee: Decodable, Equatable, Sendable {
    public let id: String
    public let reference: String
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: Cles.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        reference = try c.decodeIfPresent(String.self, forKey: .reference) ?? ""
    }
    public init(id: String = "", reference: String = "") { self.id = id; self.reference = reference }
    enum Cles: String, CodingKey { case id, reference }
}

/// Pour qui la demande est déposée.
public struct PourQui: Equatable, Hashable, Identifiable, Sendable {
    public var id: String { qualite + "/" + (sujetId ?? "-") }
    public let qualite: String
    public let sujetType: String
    public let sujetId: String?
    public let libelle: String
    public init(qualite: String, sujetType: String, sujetId: String?, libelle: String) {
        self.qualite = qualite; self.sujetType = sujetType; self.sujetId = sujetId; self.libelle = libelle
    }
}

public extension ApiClient {
    func mesDemandesDroits() async throws -> [SuiviDemandeDroits] { try await get("/rgpd/mes-demandes") }

    func deposerDemandeDroits(_ corps: DepotDroitsCorps, cle: String? = nil) async throws -> DemandeDeposee {
        try decoder(try await envoyer("POST", "/rgpd/mes-demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

public extension Module {
    static let droitsDonnees = Module(id: "droitsDonnees", titre: "Mes droits sur mes données", ordre: 163, symbole: "checkmark.shield")
}

public enum DroitsDonnees {
    /// Famille et élève ; le personnel passe par le guichet de l'établissement.
    public static let declaration = DeclarationModule(.droitsDonnees) { $0.profil == .famille || $0.profil == .eleve }

    public static let perimetreMax = 2000
    public static let aucune = "Aucune demande déposée."
    public static let deposee = "Votre demande est enregistrée."
    public static let choisirDroit = "Cochez au moins un droit."
    public static let refus = "Cette demande ne peut pas être déposée ici. Adressez-vous à l'établissement ou à son délégué à la protection des données."
    public static let mention = "Le délai de réponse est d'un mois, prolongeable de deux si la demande est complexe. L'identité du demandeur peut être vérifiée."
    public static let familleIntention = "droits-donnees:"

    /// Droits exercables, dans l'ordre d'affichage (codes du serveur).
    public static let droits: [(code: String, libelle: String)] = [
        ("acces", "Accès à mes données"),
        ("rectification", "Rectification"),
        ("effacement", "Effacement"),
        ("limitation", "Limitation du traitement"),
        ("opposition", "Opposition"),
        ("portabilite", "Portabilité"),
        ("consultations", "Qui a consulté mon dossier"),
    ]

    public static func libelleDroit(_ code: String) -> String { droits.first { $0.code == code }?.libelle ?? code }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "recue": return "Reçue"
        case "identite_a_verifier": return "Identité à vérifier"
        case "en_cours": return "En cours"
        case "a_relire": return "À relire"
        case "prete": return "Prête"
        case "remise": return "Remise"
        case "close": return "Close"
        case "refusee": return "Refusée"
        default: return e
        }
    }

    /// « 25/12/2026 » à partir d'une date ISO ; un format inattendu est rendu tel quel.
    public static func dateFr(_ iso: String) -> String {
        let j = iso.prefix(10).split(separator: "-", omittingEmptySubsequences: false)
        return j.count == 3 && j[0].count == 4 ? "\(j[2])/\(j[1])/\(j[0])" : iso
    }

    public static func titre(_ s: SuiviDemandeDroits) -> String { "\(s.reference) · \(libelleEtat(s.etat))" }

    public static func detail(_ s: SuiviDemandeDroits) -> String {
        let d = s.droits.map(libelleDroit).joined(separator: ", ")
        return [d.isEmpty ? nil : d, "reçue le \(dateFr(s.recueLe))", "réponse due avant le \(dateFr(s.prolongeeJusquAu ?? s.echeanceEffective))"]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// Les demandes en cours d'abord (ni remises, ni closes, ni refusées), puis les plus récentes.
    public static func trier(_ l: [SuiviDemandeDroits]) -> [SuiviDemandeDroits] {
        func terminee(_ s: SuiviDemandeDroits) -> Bool { ["remise", "close", "refusee"].contains(s.etat) }
        return l.sorted { a, b in
            if terminee(a) != terminee(b) { return !terminee(a) }
            if a.recueLe != b.recueLe { return a.recueLe > b.recueLe }
            return a.reference < b.reference
        }
    }

    public static func pourQuiEleve(_ eleveId: String?) -> [PourQui] {
        [PourQui(qualite: "soi_meme", sujetType: "eleve", sujetId: eleveId, libelle: "Pour moi (je suis majeur·e)"),
         PourQui(qualite: "eleve_mineur", sujetType: "eleve", sujetId: eleveId, libelle: "Pour moi (je suis mineur·e)")]
    }

    public static func pourQuiFamille(_ enfants: [(id: String, prenom: String)]) -> [PourQui] {
        [PourQui(qualite: "soi_meme", sujetType: "personne", sujetId: nil, libelle: "Pour moi-même")]
            + enfants.map { PourQui(qualite: "titulaire_autorite", sujetType: "eleve", sujetId: $0.id, libelle: "Pour mon enfant \($0.prenom)") }
    }

    public static func erreur(_ droits: Set<String>) -> String? { droits.isEmpty ? choisirDroit : nil }

    public static func corps(_ p: PourQui, _ choisis: Set<String>, _ perimetre: String) -> DepotDroitsCorps {
        let t = String(perimetre.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines).prefix(perimetreMax))
        return DepotDroitsCorps(qualite: p.qualite, sujetType: p.sujetType, sujetId: p.sujetId,
                                droits: droits.map(\.code).filter { choisis.contains($0) }, perimetreTexte: t.isEmpty ? nil : t)
    }

    /// Même demande (qui, quoi, précision) : même clé, donc un renvoi ne dépose pas deux demandes.
    public static func intention(_ c: DepotDroitsCorps) -> String {
        "droits-donnees:\(c.qualite):\(c.sujetId ?? "-"):\(c.droits.joined(separator: ","))\u{1F}\(c.perimetreTexte ?? "")"
    }

    public static func libelleDeposee(_ r: DemandeDeposee) -> String { r.reference.isEmpty ? deposee : "\(deposee) Référence : \(r.reference)." }
}
