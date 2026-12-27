import Foundation

// MARK: Famille : « Signaler un changement » (socle 4, lot A7). Miroir de `DemandesFamille.kt`.
// La famille dépose, le secrétariat décide. Coordonnées : lecture directe, jamais gardées sur le téléphone.

public struct ChampsDemande: Codable, Equatable, Hashable, Sendable {
    public var adresse: String?
    public var nom: String?
    public var prenom: String?
    public var telephone: String?
    public var relation: String?
    public var texte: String?
    public var assureur: String?
    public var numeroContrat: String?
    public var garanties: [String]?
    public var du: String?
    public var au: String?
    public init(adresse: String? = nil, nom: String? = nil, prenom: String? = nil, telephone: String? = nil, relation: String? = nil,
                texte: String? = nil, assureur: String? = nil, numeroContrat: String? = nil, garanties: [String]? = nil,
                du: String? = nil, au: String? = nil) {
        self.adresse = adresse; self.nom = nom; self.prenom = prenom; self.telephone = telephone; self.relation = relation
        self.texte = texte; self.assureur = assureur; self.numeroContrat = numeroContrat; self.garanties = garanties
        self.du = du; self.au = au
    }
}

public struct DemandeFamilleBody: Codable, Equatable, Hashable, Sendable {
    public let eleveId: String
    public let cible: String
    public let champs: ChampsDemande
    public init(eleveId: String, cible: String, champs: ChampsDemande) {
        self.eleveId = eleveId; self.cible = cible; self.champs = champs
    }
}

/// `GET /dossier/demandes-famille/mes`. `statut` : `en_attente`, `acceptee`, `refusee`, `retiree`.
public struct DemandeFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveNom: String
    public let cible: String
    public let champs: ChampsDemande
    public let statut: String
    public let decisionMotif: String?
    public let creeLe: String
}

/// Saisie brute du formulaire ; les dates sont en `jj/mm/aaaa`.
public struct SaisieChangement: Equatable, Sendable {
    public var adresse = ""
    public var prenom = ""
    public var nom = ""
    public var telephone = ""
    public var relation = ""
    public var texte = ""
    public var assureur = ""
    public var contrat = ""
    public var du = ""
    public var au = ""
    public var civile = true
    public var accident = false
    public init() {}
}

public extension Module {
    static let changements = Module(id: "changements", titre: "Signaler un changement", ordre: 112, symbole: "square.and.pencil")
}

public enum DemandesFamille {
    /// Famille seulement (le serveur exige un responsable lié à l'élève).
    public static let declaration = DeclarationModule(.changements) { c in c.profil == .famille }

    private static let toutes = ["adresse", "contact_urgence", "remise", "responsable", "situation", "assurance"]

    /// « Venir chercher l'enfant » n'est proposé qu'à qui peut autoriser les sorties (le serveur le revérifie).
    public static func cibles(peutAutoriserSorties: Bool) -> [String] { toutes.filter { $0 != "remise" || peutAutoriserSorties } }

    public static func libelleCible(_ c: String) -> String {
        switch c {
        case "adresse": return "Mon adresse"
        case "contact_urgence": return "Ajouter un contact d'urgence"
        case "remise": return "Autoriser une personne à venir chercher l'enfant"
        case "responsable": return "Signaler un changement de responsable"
        case "situation": return "Signaler un changement de situation"
        case "assurance": return "Déclarer l'assurance scolaire"
        default: return "Demande"
        }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_attente": return "En attente"
        case "acceptee": return "Acceptée"
        case "refusee": return "Refusée"
        case "retiree": return "Retirée"
        default: return s
        }
    }

    public static func retirable(_ d: DemandeFamille) -> Bool { d.statut == "en_attente" }

    private static func net(_ v: String) -> String { v.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Message de saisie incomplète, ou `nil`. Le serveur revérifie tout.
    public static func erreur(_ cible: String, _ s: SaisieChangement) -> String? {
        switch cible {
        case "adresse":
            return net(s.adresse).isEmpty ? "Indiquez votre nouvelle adresse." : nil
        case "contact_urgence", "remise":
            if net(s.nom).isEmpty || net(s.telephone).isEmpty || net(s.relation).isEmpty { return "Indiquez le nom, le téléphone et le lien avec l'enfant." }
            return net(s.relation).count > 60 ? "Le lien avec l'enfant : 60 caractères au plus." : nil
        case "responsable", "situation":
            return (5...1000).contains(net(s.texte).count) ? nil : "Expliquez le changement (5 à 1000 caractères)."
        case "assurance":
            if net(s.assureur).isEmpty { return "Indiquez le nom de l'assureur." }
            guard let du = Formulaires.dateIso(s.du), let au = Formulaires.dateIso(s.au) else { return "Indiquez les deux dates (jj/mm/aaaa)." }
            if au < du { return "La date de fin précède la date de début." }
            return !s.civile && !s.accident ? "Cochez au moins une garantie." : nil
        default:
            return "Choisissez ce que vous voulez signaler."
        }
    }

    /// Seuls les champs de la `cible` partent (minimisation) ; `nil` si la saisie est incomplète.
    public static func corps(eleveId: String, cible: String, _ s: SaisieChangement) -> DemandeFamilleBody? {
        if erreur(cible, s) != nil { return nil }
        func t(_ v: String) -> String? { net(v).isEmpty ? nil : net(v) }
        let champs: ChampsDemande
        switch cible {
        case "adresse": champs = ChampsDemande(adresse: t(s.adresse))
        case "contact_urgence", "remise":
            champs = ChampsDemande(nom: t(s.nom), prenom: t(s.prenom), telephone: t(s.telephone), relation: t(s.relation))
        case "responsable", "situation": champs = ChampsDemande(texte: t(s.texte))
        default:
            var garanties: [String] = []
            if s.civile { garanties.append("responsabilite_civile") }
            if s.accident { garanties.append("individuelle_accident") }
            champs = ChampsDemande(assureur: t(s.assureur), numeroContrat: t(s.contrat), garanties: garanties,
                                   du: Formulaires.dateIso(s.du), au: Formulaires.dateIso(s.au))
        }
        return DemandeFamilleBody(eleveId: eleveId, cible: cible, champs: champs)
    }

    private static func dateCourte(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : iso
    }

    /// Contenu d'une demande en une ligne.
    public static func resume(_ c: ChampsDemande) -> String {
        var p = [c.adresse, c.prenom, c.nom, c.telephone, c.relation, c.texte, c.assureur, c.numeroContrat].compactMap { $0 }
        if let du = c.du, let au = c.au { p.append("du \(dateCourte(du)) au \(dateCourte(au))") }
        for g in c.garanties ?? [] { p.append(g == "responsabilite_civile" ? "responsabilité civile" : "individuelle accident") }
        return p.joined(separator: " · ")
    }

    public static let mentionSante = "Le secrétariat vous demandera les pièces utiles. N'écrivez aucune donnée de santé."
    public static let mentionVerification = "Votre demande est vérifiée par le secrétariat avant d'être enregistrée."

    public static func intention(_ b: DemandeFamilleBody) -> String { "changement:\(b.eleveId):\(b.cible):\(b.champs.hashValue)" }
}

public extension ApiClient {
    func mesDemandesFamille() async throws -> [DemandeFamille] { try await get("/dossier/demandes-famille/mes") }

    /// 201 sans corps.
    func deposerDemandeFamille(_ corps: DemandeFamilleBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/dossier/demandes-famille/mes", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    /// 204.
    func retirerDemandeFamille(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/dossier/demandes-famille/mes/\(seg(id))/retirer", corps: nil, cle: cle)
    }
}
