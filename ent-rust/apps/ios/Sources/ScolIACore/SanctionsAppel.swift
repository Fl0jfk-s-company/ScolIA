import Foundation

// MARK: Discipline (socle 13, lot D11) : exclusion de cours, punition, incident depuis la ligne d'appel
// Miroir de `SanctionsAppel.kt`. Le serveur décide de tout (droit sur l'élève, exclusion une seule fois par appel et par élève,
// punitions interdites, contrôle du contenu du motif écrit pour la famille). Écritures après confirmation, clé d'intention ;
// aucun brouillon conservé hors ligne. La famille voit le motif écrit pour elle, jamais le texte interne.

public struct TypePunition: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nature: String
    public let libelle: String
    public let dureeDefautMinutes: Int?
    public let actif: Bool
    public let ordre: Int
    public init(id: String, nature: String, libelle: String, dureeDefautMinutes: Int? = nil, actif: Bool = true, ordre: Int = 0) {
        self.id = id; self.nature = nature; self.libelle = libelle; self.dureeDefautMinutes = dureeDefautMinutes; self.actif = actif; self.ordre = ordre
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        nature = try c.decode(String.self, forKey: .nature)
        libelle = try c.decode(String.self, forKey: .libelle)
        dureeDefautMinutes = try c.decodeIfPresent(Int.self, forKey: .dureeDefautMinutes)
        actif = try c.decodeIfPresent(Bool.self, forKey: .actif) ?? true
        ordre = try c.decodeIfPresent(Int.self, forKey: .ordre) ?? 0
    }
}

public struct ExclusionCoursBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let motifFamille: String
    public let travail: String
    public let accompagnePar: String
    public init(eleveId: String, motifFamille: String, travail: String, accompagnePar: String) {
        self.eleveId = eleveId; self.motifFamille = motifFamille; self.travail = travail; self.accompagnePar = accompagnePar
    }
}

public struct EleveMotifPunition: Codable, Equatable, Sendable {
    public let eleveId: String
    public let motifFamille: String
    public init(eleveId: String, motifFamille: String) { self.eleveId = eleveId; self.motifFamille = motifFamille }
}

public struct DonnerPunitionBody: Codable, Equatable, Sendable {
    public let typeId: String
    public let eleves: [EleveMotifPunition]
    public let travail: String?
    public let dureeMinutes: Int?
    public init(typeId: String, eleves: [EleveMotifPunition], travail: String? = nil, dureeMinutes: Int? = nil) {
        self.typeId = typeId; self.eleves = eleves; self.travail = travail; self.dureeMinutes = dureeMinutes
    }
}

public struct PunitionDonnee: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let eleveId: String
    public let etat: String
    public init(id: String, numero: String, eleveId: String, etat: String) { self.id = id; self.numero = numero; self.eleveId = eleveId; self.etat = etat }
}

public struct PersonneIncident: Codable, Equatable, Sendable {
    public let eleveId: String
    public let role: String
    public init(eleveId: String, role: String) { self.eleveId = eleveId; self.role = role }
}

public struct DeclarerIncidentBody: Codable, Equatable, Sendable {
    public let survenuLe: String
    public let precision: String
    public let lieuType: String
    public let faitsInternes: String
    public let gravite: String
    public let categories: [String]
    public let personnes: [PersonneIncident]
    public init(survenuLe: String, precision: String, lieuType: String, faitsInternes: String, gravite: String, categories: [String] = [], personnes: [PersonneIncident]) {
        self.survenuLe = survenuLe; self.precision = precision; self.lieuType = lieuType; self.faitsInternes = faitsInternes
        self.gravite = gravite; self.categories = categories; self.personnes = personnes
    }
}

public struct IncidentDeclare: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let etat: String
    public let gravite: String
    public let engagementObligatoire: Bool
    public init(id: String, numero: String, etat: String, gravite: String, engagementObligatoire: Bool = false) {
        self.id = id; self.numero = numero; self.etat = etat; self.gravite = gravite; self.engagementObligatoire = engagementObligatoire
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decode(String.self, forKey: .numero)
        etat = try c.decode(String.self, forKey: .etat)
        gravite = try c.decode(String.self, forKey: .gravite)
        engagementObligatoire = try c.decodeIfPresent(Bool.self, forKey: .engagementObligatoire) ?? false
    }
}

public enum SanctionsAppel {
    public static let maxMotif = 500
    public static let maxTravail = 1000
    public static let maxFaits = 8000

    public static let accompagnements = ["seul", "delegue", "adulte"]
    public static let gravites = ["ordinaire", "importante", "immediate"]
    public static let roles = ["auteur_presume", "victime", "temoin", "implique"]

    public static func libelleAccompagnement(_ a: String) -> String { ExclusionsCours.libelleAccompagnement(a) }
    public static func libelleGravite(_ g: String) -> String { FileDiscipline.libelleGravite(g) }

    public static func libelleRole(_ r: String) -> String {
        switch r {
        case "auteur_presume": return "Auteur présumé"
        case "victime": return "Victime"
        case "temoin": return "Témoin"
        case "implique": return "Impliqué"
        default: return r
        }
    }

    public static let avertissementMotif = "Ce texte sera lu par la famille : ne citez aucun autre élève, aucune information de santé, aucune insulte (le serveur refuse sinon)."
    public static let avertissementIncident = "Les faits restent internes : la famille ne les voit pas tels quels. Aucune alerte n'est envoyée : prévenez la direction vous-même si la gravité est immédiate."
    public static let messageCoupure = "La connexion a échoué : l'enregistrement n'est peut-être pas fait. Ne le renvoyez pas tout de suite : vérifiez d'abord dans la file ou sur la fiche de l'élève."

    private static func ok(_ t: String, _ max: Int) -> Bool {
        let s = t.trimmingCharacters(in: .whitespacesAndNewlines)
        return !s.isEmpty && s.count <= max
    }

    private static func net(_ t: String) -> String { t.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Natures dont le travail à faire est obligatoire (règle du serveur) : l'exclusion de cours se donne depuis l'appel, pas ici.
    public static func travailObligatoire(_ t: TypePunition?) -> Bool { t.map { ["autre", "devoir_supplementaire", "travail_reparation"].contains($0.nature) } ?? false }

    /// Types actifs par ordre : le serveur n'admet que ceux du règlement intérieur.
    public static func types(_ l: [TypePunition]) -> [TypePunition] {
        l.filter { $0.actif && $0.nature != "exclusion_cours" }.sorted { ($0.ordre, $0.libelle) < ($1.ordre, $1.libelle) }
    }

    public static func exclusion(eleveId: String, motif: String, travail: String, accompagnePar: String) -> ExclusionCoursBody? {
        guard ok(motif, maxMotif), ok(travail, maxTravail), accompagnements.contains(accompagnePar) else { return nil }
        return ExclusionCoursBody(eleveId: eleveId, motifFamille: net(motif), travail: net(travail), accompagnePar: accompagnePar)
    }

    public static func punition(typeId: String?, eleveId: String, motif: String, travail: String, dureeMinutes: Int?, travailObligatoire: Bool = false) -> DonnerPunitionBody? {
        guard let typeId, ok(motif, maxMotif) else { return nil }
        let t = net(travail)
        if travailObligatoire && t.isEmpty { return nil }
        guard t.count <= maxTravail, dureeMinutes.map({ (1...480).contains($0) }) ?? true else { return nil }
        return DonnerPunitionBody(typeId: typeId, eleves: [EleveMotifPunition(eleveId: eleveId, motifFamille: net(motif))], travail: t.isEmpty ? nil : t, dureeMinutes: dureeMinutes)
    }

    /// Fait « à l'instant », à la minute, dans la salle de cours (la ligne d'appel).
    public static func incident(eleveId: String, role: String, gravite: String, faits: String, maintenant: Date = Date()) -> DeclarerIncidentBody? {
        guard roles.contains(role), gravites.contains(gravite), ok(faits, maxFaits) else { return nil }
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return DeclarerIncidentBody(survenuLe: f.string(from: maintenant), precision: "minute", lieuType: "salle", faitsInternes: net(faits), gravite: gravite,
                                    personnes: [PersonneIncident(eleveId: eleveId, role: role)])
    }

    public static func questionExclusion(_ nom: String) -> String { "Exclure \(nom) de votre cours ? Il sera attendu à la vie scolaire. Aucun message n'est envoyé à la famille." }
    public static func questionPunition(_ nom: String, _ libelle: String) -> String { "Donner la punition « \(libelle) » à \(nom) ? Elle apparaîtra dans l'espace de la famille ; aucun message n'est envoyé." }
    public static func questionIncident(_ nom: String) -> String { "Déclarer un incident concernant \(nom) ?" }

    public static func infoExclusion(_ nom: String, _ p: PunitionDonnee) -> String { "\(nom) est exclu du cours (\(p.numero)). La vie scolaire attend son arrivée." }
    public static func infoPunition(_ nom: String, _ p: PunitionDonnee) -> String { "Punition \(p.numero) donnée à \(nom)." }
    public static func infoIncident(_ i: IncidentDeclare) -> String { "Incident \(i.numero) déclaré" + (i.gravite == "immediate" ? " : aucune alerte n'est envoyée, prévenez la direction vous-même." : ".") }

    public static func intentionExclusion(_ appelId: String, _ b: ExclusionCoursBody) -> String { "exclusion:\(appelId):\(b.eleveId)" }
    public static func intentionPunition(_ b: DonnerPunitionBody) -> String {
        "punition:\(b.typeId):\(b.eleves.map(\.eleveId).joined(separator: ",")):\(b.eleves.map(\.motifFamille).joined(separator: ","))"
    }
    public static func intentionIncident(_ b: DeclarerIncidentBody) -> String {
        "incident:\(b.personnes.map(\.eleveId).joined(separator: ",")):\(b.gravite):\(b.survenuLe):\(b.faitsInternes)"
    }
}

public extension ApiClient {
    func typesPunition() async throws -> [TypePunition] { try await get("/discipline/punitions/types") }

    func exclureDuCours(_ appelId: String, _ corps: ExclusionCoursBody, cle: String? = nil) async throws -> PunitionDonnee {
        try decoder(try await envoyer("POST", "/appels/\(seg(appelId))/discipline/exclusion", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func donnerPunition(_ corps: DonnerPunitionBody, cle: String? = nil) async throws -> [PunitionDonnee] {
        try decoder(try await envoyer("POST", "/discipline/punitions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func declarerIncident(_ corps: DeclarerIncidentBody, cle: String? = nil) async throws -> IncidentDeclare {
        try decoder(try await envoyer("POST", "/discipline/incidents", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

/// Repli quand l'exclusion n'a pas pu être transmise : l'élève ne doit pas circuler sans que la vie scolaire le sache.
public enum ExclusionRepli {
    public static let consigne = "L'exclusion n'est peut-être PAS transmise à la vie scolaire. Gardez l'élève en classe, ou faites-le accompagner et prévenez la vie scolaire de vive voix ou par téléphone. Réessayez dès que le réseau revient."
    public static let prevenue = "J'ai prévenu la vie scolaire"

    public static func banniere(_ nom: String) -> String { "Exclusion de \(nom) non transmise : prévenez la vie scolaire, puis réessayez." }

    /// Échec sans réponse fiable du serveur ; un refus motivé s'affiche tel quel.
    public static func nonTransmise(_ e: Error) -> Bool {
        switch e as? ErreurApi {
        case .horsLigne, .serveur: return true
        default: return false
        }
    }
}
