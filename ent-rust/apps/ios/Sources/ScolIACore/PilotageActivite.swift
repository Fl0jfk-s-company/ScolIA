import Foundation

// « Mon activité » et « L'établissement en chiffres » (socle 47, lots PI7 et PI9), miroir de `PilotageActivite.kt`, lecture seule.
// Routes `GET /pilotage/mon-activite` (droit `pilotage.mon_activite`, la sienne seulement) et `GET /pilotage/publications` (tout membre
// connecté : uniquement des chiffres figés et publiés par la direction). Aucun chiffre n'est calculé ici : le serveur compte, la direction
// relit et publie (seuil et masquage appliqués avant publication). Publier et retirer restent sur le web. Rien hors ligne.

/// Les gestes de l'agent connecté, sur l'année scolaire et le mois en cours (compteurs du serveur).
public struct MonActivitePilotage: Decodable, Equatable, Sendable {
    public let appelsAnnee: Int
    public let appelsMois: Int
    public let cahierAnnee: Int
    public let cahierMois: Int
    public let notesAnnee: Int
    public let notesMois: Int
    public init(appelsAnnee: Int, appelsMois: Int, cahierAnnee: Int, cahierMois: Int, notesAnnee: Int, notesMois: Int) {
        self.appelsAnnee = appelsAnnee; self.appelsMois = appelsMois; self.cahierAnnee = cahierAnnee
        self.cahierMois = cahierMois; self.notesAnnee = notesAnnee; self.notesMois = notesMois
    }
}

/// Un chiffre figé à la publication : `valeur` est déjà le texte à afficher.
public struct ChiffrePublieDto: Decodable, Equatable, Sendable, Identifiable {
    public let indicateurCode: String
    public let libelle: String
    public let valeur: String
    public var id: String { indicateurCode }
    public init(indicateurCode: String, libelle: String, valeur: String) { self.indicateurCode = indicateurCode; self.libelle = libelle; self.valeur = valeur }
}

/// Une page publiée par la direction (`publieeLe` et `periode` sont déjà mis en forme par le serveur).
public struct PublicationChiffres: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let titre: String
    public let presentation: String
    public let publieeLe: String
    public let periode: String
    public let chiffres: [ChiffrePublieDto]
    public init(id: String, titre: String, presentation: String = "", publieeLe: String, periode: String, chiffres: [ChiffrePublieDto] = []) {
        self.id = id; self.titre = titre; self.presentation = presentation; self.publieeLe = publieeLe; self.periode = periode; self.chiffres = chiffres
    }
}

public extension Module {
    static let pilotageActivite = Module(id: "pilotageActivite", titre: "Mon activité", ordre: 216, symbole: "person.crop.circle")
    static let pilotageChiffres = Module(id: "pilotageChiffres", titre: "L'établissement en chiffres", ordre: 101, symbole: "chart.bar")
}

public extension ApiClient {
    /// Sa propre activité (droit `pilotage.mon_activite`) ; refus pour un compte sans le droit.
    func monActivite() async throws -> MonActivitePilotage { try await get(PilotageActivite.chemin) }

    /// Les pages publiées, de la plus récente à la plus ancienne (vingt au plus, ordre du serveur).
    func publicationsChiffres() async throws -> [PublicationChiffres] { try await get(PilotageChiffres.chemin) }
}

public enum PilotageActivite {
    /// Personnel qui a le droit de consulter sa propre activité ; le serveur ne rend jamais celle d'un autre.
    public static let declaration = DeclarationModule(.pilotageActivite) { c in
        c.profil == .personnel && c.a("pilotage.mon_activite")
    }

    public static let chemin = "/pilotage/mon-activite"

    public static let mention = "Visible de vous seul. Ces nombres sont comptés à l'ouverture de l'écran et ne sont enregistrés nulle part."

    /// « 12 ce mois-ci, 140 cette année », les deux nombres étant ceux du serveur.
    public static func phrase(_ mois: Int, _ annee: Int) -> String { "\(mois) ce mois-ci, \(annee) cette année" }

    /// Les trois lignes de l'écran : libellé et phrase, dans l'ordre d'affichage.
    public static func lignes(_ a: MonActivitePilotage) -> [(libelle: String, phrase: String)] {
        [
            ("Appels faits", phrase(a.appelsMois, a.appelsAnnee)),
            ("Séances renseignées au cahier de textes", phrase(a.cahierMois, a.cahierAnnee)),
            ("Notes saisies", phrase(a.notesMois, a.notesAnnee)),
        ]
    }
}

public enum PilotageChiffres {
    /// Personnel qui a déjà l'accès au pilotage (`pilotage.lire`) : les familles et les élèves lisent ces chiffres sur le web.
    public static let declaration = DeclarationModule(.pilotageChiffres) { $0.profil == .personnel && $0.a("pilotage.lire") }

    public static let chemin = "/pilotage/publications"

    public static let vide = "L'établissement n'a rien publié pour le moment."

    /// Les libellés du catalogue commencent par une minuscule : la page lue par les familles la relève.
    public static func libelle(_ c: ChiffrePublieDto) -> String { c.libelle.prefix(1).uppercased() + c.libelle.dropFirst() }

    public static func ligne(_ c: ChiffrePublieDto) -> String { "\(libelle(c)) : \(c.valeur)" }

    public static func entete(_ p: PublicationChiffres) -> String { "Chiffres du \(p.periode), publiés le \(p.publieeLe)." }
}
