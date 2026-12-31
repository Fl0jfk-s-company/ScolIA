import Foundation

// Suivi, côté personnel (socle 36, lot SO10 mobile), miroir de `SuiviPersonnel.kt`. Sources : `ent-db/src/suivi_so3.rs`,
// `ent-db/src/suivi_so4.rs`, `ent-api/src/suivi_so3.rs`, `ent-api/src/suivi_so4.rs`. Signaler une préoccupation (tout le
// personnel), traiter les files adressées, tenir l'agenda. Le serveur reste seul juge (R-SOC11). **Aucune notification**
// (R-SOC6). Seul le brouillon d'un signalement non envoyé est gardé, chiffré, effacé à l'envoi ou après 24 h (SOC-303). La
// cellule peut valider une information préoccupante avec une session passkey, sans copie locale. Reste sur le web : rédaction
// de l'IP, veille, fonds social.

/// Un dossier de protection (statut seulement, jamais les suites).
public struct DossierIp: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nature: String
    public let etat: String
    public let versions: Int
    public let derniereValidee: Bool
    public init(id: String, eleveId: String, nature: String, etat: String, versions: Int, derniereValidee: Bool) {
        self.id = id; self.eleveId = eleveId; self.nature = nature; self.etat = etat
        self.versions = versions; self.derniereValidee = derniereValidee
    }
}

public struct VersionIpMobile: Decodable, Equatable, Sendable {
    public let numero: Int
    public let texte: String
}

public struct CaptureBody: Encodable, Equatable, Sendable {
    public let nom: String
    public let contenuBase64: String
    public init(nom: String, contenuBase64: String) { self.nom = nom; self.contenuBase64 = contenuBase64 }
}

public struct LigneDemande: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let typeActuel: String
    public let pourCamarade: Bool
    public let le: String
    public let priseLe: String?
    public let clotureeLe: String?
    public init(id: String, eleveId: String, typeActuel: String, pourCamarade: Bool = false, le: String, priseLe: String? = nil, clotureeLe: String? = nil) {
        self.id = id; self.eleveId = eleveId; self.typeActuel = typeActuel; self.pourCamarade = pourCamarade
        self.le = le; self.priseLe = priseLe; self.clotureeLe = clotureeLe
    }
    enum CodingKeys: String, CodingKey { case id, eleveId, typeActuel, pourCamarade, le, priseLe, clotureeLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        typeActuel = try c.decode(String.self, forKey: .typeActuel)
        pourCamarade = try c.decodeIfPresent(Bool.self, forKey: .pourCamarade) ?? false
        le = try c.decode(String.self, forKey: .le)
        priseLe = try c.decodeIfPresent(String.self, forKey: .priseLe)
        clotureeLe = try c.decodeIfPresent(String.self, forKey: .clotureeLe)
    }
}

public struct DetailDemande: Decodable, Equatable, Sendable {
    public let ligne: LigneDemande
    public let message: String?
    public let reponses: [ReponseDemande]
    enum CodingKeys: String, CodingKey { case ligne, message, reponses }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        ligne = try c.decode(LigneDemande.self, forKey: .ligne)
        message = try c.decodeIfPresent(String.self, forKey: .message)
        reponses = try c.decodeIfPresent([ReponseDemande].self, forKey: .reponses) ?? []
    }
}

public struct RdvAgenda: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let demandeId: String?
    public let debut: String
    public let fin: String
    public let etat: String
    public init(id: String, eleveId: String, demandeId: String? = nil, debut: String, fin: String, etat: String) {
        self.id = id; self.eleveId = eleveId; self.demandeId = demandeId; self.debut = debut; self.fin = fin; self.etat = etat
    }
}

public struct LignePreoccupation: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let origine: String
    public let destinataireCercle: String
    public let dangerImmediat: Bool
    public let le: String
    public let priseLe: String?
    public let orientationCode: String?
    public let escalade: String?
    public init(id: String, eleveId: String, origine: String, destinataireCercle: String, dangerImmediat: Bool = false, le: String, priseLe: String? = nil, orientationCode: String? = nil, escalade: String? = nil) {
        self.id = id; self.eleveId = eleveId; self.origine = origine; self.destinataireCercle = destinataireCercle
        self.dangerImmediat = dangerImmediat; self.le = le; self.priseLe = priseLe; self.orientationCode = orientationCode; self.escalade = escalade
    }
    enum CodingKeys: String, CodingKey { case id, eleveId, origine, destinataireCercle, dangerImmediat, le, priseLe, orientationCode, escalade }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        origine = try c.decode(String.self, forKey: .origine)
        destinataireCercle = try c.decode(String.self, forKey: .destinataireCercle)
        dangerImmediat = try c.decodeIfPresent(Bool.self, forKey: .dangerImmediat) ?? false
        le = try c.decode(String.self, forKey: .le)
        priseLe = try c.decodeIfPresent(String.self, forKey: .priseLe)
        orientationCode = try c.decodeIfPresent(String.self, forKey: .orientationCode)
        escalade = try c.decodeIfPresent(String.self, forKey: .escalade)
    }
}

public struct DetailPreoccupation: Decodable, Equatable, Sendable {
    public let ligne: LignePreoccupation
    public let texte: String
    public let complements: [String]
    public let dossierId: String?
    enum CodingKeys: String, CodingKey { case ligne, texte, complements, dossierId }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        ligne = try c.decode(LignePreoccupation.self, forKey: .ligne)
        texte = try c.decode(String.self, forKey: .texte)
        complements = try c.decodeIfPresent([String].self, forKey: .complements) ?? []
        dossierId = try c.decodeIfPresent(String.self, forKey: .dossierId)
    }
}

/// Corps de `POST /suivi/preoccupations`.
public struct SignalementBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let origine: String
    public let destinataireCercle: String
    public let dangerImmediat: Bool
    public let texte: String
}

struct ReponseProBody: Encodable, Sendable { let texte: String }
public struct OrientationBody: Encodable, Equatable, Sendable {
    public let orientation: String
    public let motifCode: String?
}
public struct Orientee: Decodable, Equatable, Sendable {
    public let dossierId: String?
}
struct EtatRdvBody: Encodable, Sendable { let etat: String }

public enum SuiviPersonnel {
    public static let texteMax = 20_000
    public static let reponseMax = 5_000

    public static let rappel = "Décris ce que tu as vu ou entendu, sans interpréter. Seuls les destinataires choisis le liront. Si un élève est en danger maintenant, appelle le 15 ou le 17."

    public static let destinataires: [ChoixParler] = [
        ChoixParler("protection", "La cellule de protection"),
        ChoixParler("psy", "La psychologue"),
        ChoixParler("social", "L'assistant social"),
    ]
    public static func libelleDestinataire(_ code: String) -> String { destinataires.first { $0.code == code }?.libelle ?? "Destinataire inconnu" }

    public static let origines: [ChoixParler] = [
        ChoixParler("direct", "Constaté ou confié directement"),
        ChoixParler("appel", "Pendant l'appel"),
        ChoixParler("message", "Dans un message"),
        ChoixParler("main_courante", "Main courante"),
        ChoixParler("discipline", "Discipline"),
        ChoixParler("infirmerie", "Infirmerie"),
        ChoixParler("inclusion", "Inclusion"),
        ChoixParler("internat", "Internat"),
    ]
    public static func libelleOrigine(_ code: String) -> String { origines.first { $0.code == code }?.libelle ?? code }

    public static let orientations: [ChoixParler] = [
        ChoixParler("ip", "Information préoccupante"),
        ChoixParler("signalement", "Signalement"),
        ChoixParler("psy", "Psychologue"),
        ChoixParler("social", "Assistant social"),
        ChoixParler("veille", "Cellule de veille"),
        ChoixParler("sans_suite", "Sans suite"),
    ]
    public static func libelleOrientation(_ code: String) -> String { orientations.first { $0.code == code }?.libelle ?? code }

    public static let motifsSansSuite: [ChoixParler] = [
        ChoixParler("sans_objet", "Sans objet"),
        ChoixParler("deja_connu", "Déjà connu"),
        ChoixParler("complement_demande", "Complément demandé"),
        ChoixParler("traite_ailleurs", "Traité ailleurs"),
        ChoixParler("autre", "Autre"),
    ]

    public static let etatsRdv: [ChoixParler] = [ChoixParler("tenu", "Tenu"), ChoixParler("absent", "Absent"), ChoixParler("annule", "Annulé")]

    private static func libelleDestinataireDemande(_ code: String) -> String {
        switch code {
        case "psy": return "Psychologue"
        case "social": return "Assistant social"
        case "infirmerie": return "Infirmerie"
        case "cpe": return "Vie scolaire"
        case "adulte_confiance": return "Adulte de confiance"
        default: return code
        }
    }

    public static func erreurSignalement(eleveChoisi: Bool, texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        if !eleveChoisi { return "Choisis l'élève concerné." }
        if t.isEmpty { return "Décris ce qui t'inquiète." }
        if t.count > texteMax { return "Le texte est trop long." }
        return nil
    }

    public static func corpsSignalement(eleveId: String, origine: String, cercle: String, danger: Bool, texte: String) -> SignalementBody {
        SignalementBody(eleveId: eleveId, origine: origine, destinataireCercle: cercle, dangerImmediat: danger, texte: texte.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    public static func intention(_ c: SignalementBody) -> String {
        "suivi-signalement:\(c.eleveId):\(c.destinataireCercle):\(c.dangerImmediat):\(c.texte)"
    }

    public static func erreurReponse(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Écris ta réponse." }
        if t.count > reponseMax { return "La réponse est trop longue." }
        return nil
    }

    public static func corpsOrientation(_ orientation: String, motif: String?) -> OrientationBody {
        OrientationBody(orientation: orientation, motifCode: orientation == "sans_suite" ? motif : nil)
    }

    public static func erreurOrientation(_ orientation: String, motif: String?) -> String? {
        orientation == "sans_suite" && motif == nil ? "Choisis un motif." : nil
    }

    public static func dateHeure(_ iso: String) -> String { ParlerQuelquun.dateHeure(iso) }

    public static func statutDemande(_ d: LigneDemande) -> String {
        if d.clotureeLe != nil { return "Terminée" }
        if let p = d.priseLe { return "Prise le \(dateHeure(p))" }
        return "À prendre"
    }

    public static func titreDemande(_ d: LigneDemande) -> String {
        libelleDestinataireDemande(d.typeActuel) + (d.pourCamarade ? " · pour un camarade" : "")
    }

    /// Les demandes à prendre d'abord, puis les plus anciennes devant.
    public static func ordonnerDemandes(_ l: [LigneDemande]) -> [LigneDemande] {
        l.sorted {
            let a = ($0.clotureeLe != nil, $0.priseLe != nil, $0.le), b = ($1.clotureeLe != nil, $1.priseLe != nil, $1.le)
            if a.0 != b.0 { return !a.0 }
            if a.1 != b.1 { return !a.1 }
            return a.2 < b.2
        }
    }

    public static func statutPreoccupation(_ p: LignePreoccupation) -> String {
        if let o = p.orientationCode { return "Orientée : \(libelleOrientation(o))" }
        if let pr = p.priseLe { return "Prise le \(dateHeure(pr))" }
        if p.escalade == "chef" { return "Non prise : remontée au chef d'établissement" }
        if p.escalade == "delegue" { return "Non prise : remontée au délégué" }
        return "À prendre"
    }

    public static func titrePreoccupation(_ p: LignePreoccupation) -> String {
        (p.dangerImmediat ? "DANGER IMMÉDIAT · " : "") + libelleOrigine(p.origine) + " · " + libelleDestinataire(p.destinataireCercle)
    }

    /// Le danger immédiat passe devant, puis les non prises, puis les plus anciennes.
    public static func ordonnerPreoccupations(_ l: [LignePreoccupation]) -> [LignePreoccupation] {
        l.sorted {
            if $0.dangerImmediat != $1.dangerImmediat { return $0.dangerImmediat }
            if ($0.orientationCode != nil) != ($1.orientationCode != nil) { return $0.orientationCode == nil }
            if ($0.priseLe != nil) != ($1.priseLe != nil) { return $0.priseLe == nil }
            return $0.le < $1.le
        }
    }

    public static func libelleRdv(_ r: RdvAgenda) -> String {
        let etat: String
        switch r.etat {
        case "propose": etat = "proposé, en attente de l'élève"
        case "confirme": etat = "confirmé"
        case "tenu": etat = "tenu"
        case "absent": etat = "absent"
        case "annule": etat = "annulé"
        default: etat = r.etat
        }
        return "\(dateHeure(r.debut)) : \(etat)"
    }

    /// Un rendez-vous confirmé se clôt (tenu, absent) ; un rendez-vous proposé ou confirmé peut être annulé.
    public static func etatsPossibles(_ r: RdvAgenda) -> [ChoixParler] {
        switch r.etat {
        case "confirme": return etatsRdv
        case "propose": return etatsRdv.filter { $0.code == "annule" }
        default: return []
        }
    }

    public static func ordonnerAgenda(_ l: [RdvAgenda]) -> [RdvAgenda] { l.sorted { $0.debut < $1.debut } }

    public static let droitValiderIp = "suivi.ip.valider"
    public static let messageValidationPasskey = "La validation exige une session ouverte avec votre passkey : reconnectez-vous avec elle."

    /// Le billet de sortie neutre ne s'émet que pour un rendez-vous confirmé (SOC-155).
    public static func billetPossible(_ r: RdvAgenda) -> Bool { r.etat == "confirme" }

    /// Les dossiers dont la dernière version attend une validation.
    public static func aValider(_ l: [DossierIp]) -> [DossierIp] { l.filter { $0.etat != "close" && $0.versions > 0 && !$0.derniereValidee } }

    public static func libelleNatureIp(_ code: String) -> String { code == "signalement" ? "Signalement" : "Information préoccupante" }
}

public extension ApiClient {
    func billetSortie(_ rdvId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/rdv/\(seg(rdvId))/billet-sortie", corps: nil, cle: cle)
    }
    func joindreCapture(_ preoccupationId: String, _ corps: CaptureBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/preoccupations/\(seg(preoccupationId))/captures", corps: try Self.encodeur.encode(corps), cle: cle)
    }
    func dossiersProtection() async throws -> [DossierIp] { try await get("/suivi/protection/dossiers") }
    func versionsIp(_ dossierId: String) async throws -> [VersionIpMobile] { try await get("/suivi/protection/dossiers/\(seg(dossierId))/versions") }
    func validerIp(_ dossierId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/protection/dossiers/\(seg(dossierId))/validation", corps: nil, cle: cle)
    }
    func signalerPreoccupation(_ corps: SignalementBody, cle: String? = nil) async throws -> CreeSuivi {
        try decoder(try await envoyer("POST", "/suivi/preoccupations", corps: try Self.encodeur.encode(corps), cle: cle))
    }
    func demandesAtraiter(ouvertes: Bool = true) async throws -> [LigneDemande] { try await get("/suivi/demandes/file?ouvertes=\(ouvertes)") }
    func lireDemande(_ id: String) async throws -> DetailDemande { try await get("/suivi/demandes/\(seg(id))") }
    func prendreDemande(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/demandes/\(seg(id))/prise", corps: nil, cle: cle)
    }
    func repondreDemande(_ id: String, texte: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/demandes/\(seg(id))/reponse", corps: try Self.encodeur.encode(ReponseProBody(texte: texte)), cle: cle)
    }
    func cloturerDemande(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/demandes/\(seg(id))/cloture", corps: nil, cle: cle)
    }
    func agendaSuivi() async throws -> [RdvAgenda] { try await get("/suivi/rdv/agenda") }
    func etatRdvSuivi(_ id: String, etat: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/rdv/\(seg(id))/etat", corps: try Self.encodeur.encode(EtatRdvBody(etat: etat)), cle: cle)
    }
    func preoccupationsAtraiter(ouvertes: Bool = true) async throws -> [LignePreoccupation] { try await get("/suivi/preoccupations/file?ouvertes=\(ouvertes)") }
    func lirePreoccupation(_ id: String) async throws -> DetailPreoccupation { try await get("/suivi/preoccupations/\(seg(id))") }
    func prendrePreoccupation(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/preoccupations/\(seg(id))/prise", corps: nil, cle: cle)
    }
    func orienterPreoccupation(_ id: String, _ corps: OrientationBody, cle: String? = nil) async throws -> Orientee {
        try decoder(try await envoyer("POST", "/suivi/preoccupations/\(seg(id))/orientation", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Suivi des élèves » (socle 36, SO10) : le personnel signale, traite ses files et tient son agenda.
    public static let suiviPersonnel = Module(id: "suiviPersonnel", titre: "Suivi des élèves", ordre: 232, symbole: "heart.text.square")
}

extension DeclarationModule {
    public static let suiviPersonnel = DeclarationModule(.suiviPersonnel) {
        $0.profil == .personnel && (
            $0.a("suivi.preoccupation.signaler") || $0.a("suivi.preoccupation.traiter") ||
                $0.a("suivi.demande.traiter") || $0.a("suivi.rdv.gerer") || $0.a(SuiviPersonnel.droitValiderIp)
        )
    }
}
