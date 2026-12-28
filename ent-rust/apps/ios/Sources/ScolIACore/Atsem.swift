import Foundation

// Premier degré (socle 50, lot L35) : « Ma classe » de l'ATSEM. Miroir de `Atsem.kt`. Sources : `ent-types/src/ecole.rs`
// (`ClasseAtsemDto`, `EleveAtsemDto`), `GET /ecoles/atsem/classes`. Le serveur ne donne à l'ATSEM que la liste (prénom et nom) des
// élèves de la ou des classes où il est affecté aujourd'hui : ni appel, ni dossier, ni photo, ni écriture. L'appli n'ajoute aucun
// droit. Jamais de cache hors ligne.

public extension Module {
    static let atsem = Module(id: "atsem", titre: "Ma classe", ordre: 103, symbole: "person.3")
}

public struct EleveAtsem: Decodable, Equatable, Sendable {
    public let prenom: String
    public let nom: String
    public init(prenom: String, nom: String) { self.prenom = prenom; self.nom = nom }
}

public struct ClasseAtsem: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { classeId }
    public let classeId: String
    public let libelle: String
    public let eleves: [EleveAtsem]
    public init(classeId: String, libelle: String, eleves: [EleveAtsem]) { self.classeId = classeId; self.libelle = libelle; self.eleves = eleves }
}

public extension ApiClient {
    func classesAtsem() async throws -> [ClasseAtsem] { try await get("/ecoles/atsem/classes") }
}

public enum Atsem {
    /// Le serveur n'expose aucun droit propre à l'ATSEM (la fonction vient de l'équipe de classe) : l'écran est proposé au personnel
    /// qui n'a pas déjà l'écran « École » ; le serveur juge, une personne non affectée voit « aucune classe ».
    public static let declaration = DeclarationModule(.atsem) { c in
        c.profil == .personnel && !(c.enseigne || c.a("appel.faire_tout") || c.a("cahier.viser"))
    }

    public static let aucuneClasse = "Vous n'êtes affecté(e) comme ATSEM à aucune classe aujourd'hui. L'affectation se gère sur le web, auprès de la direction de l'école."
    public static let indisponible = "Information non disponible."
    public static let rappel = "Liste réservée à votre travail en classe : ne la diffusez pas."

    public static func resume(_ c: ClasseAtsem) -> String {
        switch c.eleves.count {
        case 0: return "Aucun élève"
        case 1: return "1 élève"
        default: return "\(c.eleves.count) élèves"
        }
    }

    public static func nomComplet(_ e: EleveAtsem) -> String { "\(e.prenom) \(e.nom)" }

    /// Classes par libellé, élèves par nom puis prénom (le serveur les rend déjà ainsi ; l'ordre est reposé pour ne pas en dépendre).
    public static func ordonnees(_ l: [ClasseAtsem]) -> [ClasseAtsem] {
        l.sorted { $0.libelle.lowercased() < $1.libelle.lowercased() }.map { c in
            ClasseAtsem(classeId: c.classeId, libelle: c.libelle, eleves: c.eleves.sorted { ($0.nom.lowercased(), $0.prenom.lowercased()) < ($1.nom.lowercased(), $1.prenom.lowercased()) })
        }
    }
}
