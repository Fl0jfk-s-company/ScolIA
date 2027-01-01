import Foundation

// Instances et vie démocratique (socle 46, lots DEM0 et DEM1), lecture seule. Miroir de `Instances.kt` : le personnel qui lit les
// instances voit celles de l'année, l'état de leur composition (jamais de coordonnées) et ses propres mandats. Créations, mandats,
// scrutins des délégués et saisies restent sur le web (D-003). Décodé avec `.convertFromSnakeCase`.

public struct AnneeCouranteMobile: Decodable, Equatable, Sendable {
    public let anneeId: String
    public let libelle: String
    public init(anneeId: String, libelle: String) { self.anneeId = anneeId; self.libelle = libelle }
}

public struct InstanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeCode: String?
    public let libelle: String
    public let du: String
    public let au: String?
    public let etat: String
    public init(id: String, typeCode: String? = nil, libelle: String, du: String, au: String? = nil, etat: String) {
        self.id = id; self.typeCode = typeCode; self.libelle = libelle; self.du = du; self.au = au; self.etat = etat
    }
}

/// Seuls les indicateurs utiles à la lecture sont décodés ; les sièges restent sur le web.
public struct CompositionMobile: Decodable, Equatable, Sendable {
    public let instance: InstanceMobile
    public let date: String
    public let enExerciceDeliberatif: Int
    public let vacants: Int
    public let complete: Bool
    public init(instance: InstanceMobile, date: String, enExerciceDeliberatif: Int, vacants: Int, complete: Bool) {
        self.instance = instance; self.date = date; self.enExerciceDeliberatif = enExerciceDeliberatif
        self.vacants = vacants; self.complete = complete
    }
}

public struct MandatMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let instanceId: String
    public let instanceLibelle: String
    public let collegeCode: String?
    /// `titulaire` ou `suppleant`.
    public let qualite: String
    public let fondement: String
    public let du: String
    public let auPrevu: String?
    public let closLe: String?
    public init(id: String, instanceId: String, instanceLibelle: String, collegeCode: String? = nil, qualite: String,
                fondement: String, du: String, auPrevu: String? = nil, closLe: String? = nil) {
        self.id = id; self.instanceId = instanceId; self.instanceLibelle = instanceLibelle; self.collegeCode = collegeCode
        self.qualite = qualite; self.fondement = fondement; self.du = du; self.auPrevu = auPrevu; self.closLe = closLe
    }
}

// Élections et séances (lots DEM2 à DEM6), lecture seule pour les électeurs et les élus.
public struct ElectionMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let dateScrutin: String
    public let etat: String
}

public struct CandidatElectionMobile: Decodable, Equatable, Sendable { public let nom: String }
public struct ListeElectionMobile: Decodable, Equatable, Sendable {
    public let libelle: String
    public let candidats: [CandidatElectionMobile]
}
public struct EluMobile: Decodable, Equatable, Sendable { public let nom: String }

public struct MonElectionMobile: Decodable, Equatable, Identifiable, Sendable {
    public let election: ElectionMobile
    public let listes: [ListeElectionMobile]
    public let elus: [EluMobile]
    /// Une candidature à mon nom attend mon accord.
    public let accordAttendu: Bool?
    public var id: String { election.id }
}

public struct MonScrutinMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let classe: String
    public let dateScrutin: String
    public let etat: String
    public let professeurPrincipal: Bool
    public let candidat: Bool
    /// Un élève peut se porter candidat tant que les candidatures sont ouvertes.
    public var candidatureOuverte: Bool { etat == "ouvert" && !candidat && !professeurPrincipal }
}

public struct SeanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let instanceLibelle: String
    public let numero: Int
    public let dateSeance: String
    public let heure: String
    public let lieu: String?
    public let etat: String
    public let pvEtat: String?
}

public struct VoteMobile: Decodable, Equatable, Sendable { public let adopte: Bool }
public struct PointMobile: Decodable, Equatable, Sendable {
    public let intitule: String
    public let vote: VoteMobile?
}

public struct MaSeanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let seance: SeanceMobile
    public let points: [PointMobile]
    public let pieces: [PieceSeanceMobile]?
    /// Projet diffusé aux membres, ou procès-verbal approuvé.
    public let pvTexte: String?
    public var id: String { seance.id }
}

/// Un document du dossier de séance ; le serveur retire ce qu'un élève ne doit pas voir.
public struct PieceSeanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let intitule: String
    public let mime: String?
}

private struct LienPieceSeance: Decodable { let url: String }

public extension ApiClient {
    /// Octets d'un document de séance : un lien court, suivi aussitôt.
    func octetsPieceSeance(_ id: String) async throws -> Data {
        let brut = try await envoyer("POST", "/seances/pieces/\(seg(id))/lien", corps: nil)
        return try await octetsSignes(try JSONDecoder().decode(LienPieceSeance.self, from: brut).url)
    }
}

public extension Module {
    static let mesInstances = Module(id: "mesInstances", titre: "Mes instances", ordre: 98, symbole: "person.3")
    static let instances = Module(id: "instances", titre: "Instances", ordre: 147, symbole: "list.bullet")
}

public enum CheminsInstances {
    public static let mesElections = "/mes-instances/elections"
    public static let mesSeances = "/mes-instances/seances"
    public static let anneeCourante = "/instances/annee-courante"
    public static let mesMandats = "/mandats/mes"
    public static func instances(annee: String) -> String { "/instances?annee=\(q(annee))" }
    public static func composition(_ id: String, date: String) -> String { "/instances/\(seg(id))/composition?date=\(q(date))" }
}

public extension ApiClient {
    func mesElections() async throws -> [MonElectionMobile] { try await get(CheminsInstances.mesElections) }
    func mesSeances() async throws -> [MaSeanceMobile] { try await get(CheminsInstances.mesSeances) }
    func anneeCouranteInstances() async throws -> AnneeCouranteMobile? { try await get(CheminsInstances.anneeCourante) }
    func instancesDeLAnnee(_ annee: String) async throws -> [InstanceMobile] { try await get(CheminsInstances.instances(annee: annee)) }
    func compositionInstance(_ id: String, date: String) async throws -> CompositionMobile {
        try await get(CheminsInstances.composition(id, date: date))
    }
    func mesMandatsInstances() async throws -> [MandatMobile] { try await get(CheminsInstances.mesMandats) }
}

public enum Instances {
    /// Visible du personnel qui lit les instances ; le serveur reste seul juge.
    public static let declaration = DeclarationModule(.instances) { c in
        c.profil == .personnel && c.aEtablissement("instances.lire")
    }

    /// Familles et élèves : leurs élections et leurs séances (le personnel les trouve dans « Instances »).
    public static let declarationMes = DeclarationModule(.mesInstances) { c in c.profil != .personnel }

    public static func libelleEtatElection(_ e: String) -> String {
        switch e {
        case "liste_figee": return "Candidatures ouvertes"
        case "candidatures_arretees": return "Vote en cours"
        case "close", "saisie", "ecart", "departage_requis": return "Dépouillement"
        case "calculee": return "Résultats à proclamer"
        case "proclamee": return "Résultats proclamés"
        default: return "État à préciser"
        }
    }

    public static func libellePoint(_ p: PointMobile) -> String {
        guard let v = p.vote else { return p.intitule }
        return "\(p.intitule) : \(v.adopte ? "adopté" : "rejeté")"
    }

    public static func libelleQualite(_ q: String) -> String {
        switch q {
        case "titulaire": return "Titulaire"
        case "suppleant": return "Suppléant"
        default: return "Qualité à préciser"
        }
    }

    public static func libelleFondement(_ f: String) -> String {
        switch f {
        case "election": return "Élu"
        case "designation": return "Désigné"
        case "de_droit": return "De droit"
        case "tirage_au_sort": return "Tiré au sort"
        default: return "Fondement à préciser"
        }
    }

    public static func libelleComposition(_ c: CompositionMobile) -> String {
        c.complete ? "Composition complète" : "Composition incomplète : \(c.vacants) siège(s) vacant(s)"
    }

    public static func libelleMandat(_ m: MandatMobile) -> String {
        let fin = m.closLe.map { "clos le \($0)" } ?? m.auPrevu.map { "jusqu'au \($0)" } ?? "sans fin prévue"
        return "\(libelleQualite(m.qualite)) · \(libelleFondement(m.fondement)) · depuis le \(m.du), \(fin)"
    }
}

// Annuaire des élus, accords aux associations de parents et projets des élèves (CVL, CVC).
public struct EluAnnuaireMobile: Decodable, Equatable, Sendable {
    public let instanceLibelle: String
    public let collegeLibelle: String?
    public let qualite: String
    public let nom: String
    public let classe: String?
}

public struct AssociationMobile: Decodable, Equatable, Sendable {
    public let nom: String
    public let contactPublic: String?
}

public struct AnnuaireElusMobile: Decodable, Equatable, Sendable {
    public let elus: [EluAnnuaireMobile]
    public let associations: [AssociationMobile]
    public init(elus: [EluAnnuaireMobile], associations: [AssociationMobile]) { self.elus = elus; self.associations = associations }
}

public struct AccordAssoMobile: Decodable, Equatable, Sendable {
    public let associationId: String
    public let nom: String
    public let accorde: Bool
}

public struct MesAccordsMobile: Decodable, Equatable, Sendable {
    public let concerne: Bool
    public let accords: [AccordAssoMobile]
    public init(concerne: Bool, accords: [AccordAssoMobile]) { self.concerne = concerne; self.accords = accords }
}

public struct ProjetElevesMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let instanceLibelle: String
    public let titre: String
    public let etat: String
    public let reponse: String?
}

public struct MesProjetsMobile: Decodable, Equatable, Sendable {
    public let projets: [ProjetElevesMobile]
    public init(projets: [ProjetElevesMobile]) { self.projets = projets }
}

public extension ApiClient {
    func annuaireElus() async throws -> AnnuaireElusMobile { try await get("/elus/annuaire") }
    func mesAccordsAssociations() async throws -> MesAccordsMobile { try await get("/elus/mes-accords") }
    func poserAccordAssociation(_ id: String, accorde: Bool) async throws {
        let corps = try JSONSerialization.data(withJSONObject: ["accorde": accorde])
        _ = try await envoyer("POST", "/elus/mes-accords/\(seg(id))", corps: corps)
    }
    func accepterCandidature(_ election: String) async throws {
        _ = try await envoyer("POST", "/elections-ca/\(seg(election))/accord", corps: nil)
    }
    func mesScrutins() async throws -> [MonScrutinMobile] { try await get("/mes-instances/scrutins") }
    func mePorterCandidat(_ scrutin: String) async throws {
        _ = try await envoyer("POST", "/mes-instances/scrutins/\(seg(scrutin))/candidature", corps: nil)
    }
    func mesProjetsEleves() async throws -> MesProjetsMobile { try await get("/mes-projets-eleves") }
}

// Représentants des parents (DEM7) et vote de séance (DEM11, éteint par défaut : `actif` est faux tant que la plateforme ne
// l'allume pas). Publier, désigner les représentants et ouvrir ou clore un vote restent sur le web.
public struct DestinationRepMobile: Decodable, Equatable, Sendable {
    public let classeId: String?
    public let libelle: String
    public let representants: [String]
}

public struct MessageRepMobile: Decodable, Equatable, Sendable {
    public let auteur: String
    public let deMoi: Bool
    public let texte: String
}

public struct FilRepMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let sujet: String
    public let destinataire: String
    public let recu: Bool
    public let messages: [MessageRepMobile]
}

public struct PublicationRepMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let destinataire: String
    public let auteur: String
    public let titre: String
    public let texte: String
}

public struct EspaceRepMobile: Decodable, Equatable, Sendable {
    public let destinations: [DestinationRepMobile]
    public let fils: [FilRepMobile]
    public let publications: [PublicationRepMobile]
    public init(destinations: [DestinationRepMobile] = [], fils: [FilRepMobile] = [], publications: [PublicationRepMobile] = []) {
        self.destinations = destinations
        self.fils = fils
        self.publications = publications
    }
}

public struct ScrutinSeanceMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let intitule: String
    public let instanceLibelle: String
    public let secret: Bool
    public let votants: Int
    public let attendus: Int
    public let mesVoix: Int
}

public struct VoteSeanceMobile: Decodable, Equatable, Sendable {
    public let actif: Bool
    public let scrutins: [ScrutinSeanceMobile]
    public init(actif: Bool = false, scrutins: [ScrutinSeanceMobile] = []) { self.actif = actif; self.scrutins = scrutins }
}

/// Limite du vote secret, dite à l'écran (même phrase que le web).
public let limiteVoteSecret = "Vote secret : aucun écran ni aucun bulletin ne porte votre nom, mais un administrateur de la base de données pourrait rapprocher qui a voté quoi."

/// Choix proposés sur un bulletin de séance : code envoyé et libellé affiché.
public let choixVoteSeance: [(code: String, libelle: String)] = [
    ("pour", "Pour"), ("contre", "Contre"), ("abstention", "Abstention"), ("refus", "Ne prend pas part au vote"),
]

public extension ApiClient {
    func espaceRepresentants() async throws -> EspaceRepMobile { try await get("/representants") }

    func ecrireAuxRepresentants(classeId: String?, sujet: String, texte: String) async throws {
        var objet: [String: Any] = ["sujet": sujet, "texte": texte]
        objet["classe_id"] = classeId ?? NSNull()
        _ = try await envoyer("POST", "/representants/fils", corps: try JSONSerialization.data(withJSONObject: objet))
    }

    func repondreAuFil(_ fil: String, texte: String) async throws {
        let corps = try JSONSerialization.data(withJSONObject: ["texte": texte])
        _ = try await envoyer("POST", "/representants/fils/\(seg(fil))/reponses", corps: corps)
    }

    func mesVotesSeance() async throws -> VoteSeanceMobile { try await get("/vote-seance/mes-votes") }

    func voterEnSeance(_ scrutin: String, choix: String) async throws {
        let corps = try JSONSerialization.data(withJSONObject: ["choix": choix])
        _ = try await envoyer("POST", "/vote-seance/scrutins/\(seg(scrutin))/voix", corps: corps)
    }
}
