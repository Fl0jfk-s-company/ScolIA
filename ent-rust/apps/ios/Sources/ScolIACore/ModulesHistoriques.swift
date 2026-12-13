import Foundation

/// Règles de visibilité des modules d'origine (avant le registre). Les nouveaux modules ne s'ajoutent **pas** ici :
/// ils déclarent leur propre fichier. Chaque règle reprend à l'identique l'ancien calcul de `Capacites.espace`
/// (`CapacitesCaracterisationTests` le prouve sur 4 096 jeux de droits par profil, avec l'empreinte partagée avec Kotlin).
public enum ModulesHistoriques {
    private static func famille(_ c: ContexteModule) -> Bool { c.profil == .eleve || c.profil == .famille }
    private static func personnel(_ c: ContexteModule, _ regle: (ContexteModule) -> Bool) -> Bool {
        c.profil == .personnel && regle(c)
    }

    public static let declarations: [DeclarationModule] = [
        DeclarationModule(.accueil, priorite: 0) { _ in true },
        // Cours du professeur (mes classes / groupes) ou déclaration d'absences ; créneaux filtrés côté serveur.
        DeclarationModule(.appel, priorite: 1) { c in
            personnel(c) { ($0.a("absences.lire") && $0.enseigne) || $0.a("absences.declarer") }
        },
        DeclarationModule(.vieScolaire, priorite: 2) { c in
            personnel(c) {
                $0.aEtablissement("absences.lire") || $0.a("appel.verifier") || $0.a("absences.justifier") || $0.a("assiduite.signaler")
            }
        },
        DeclarationModule(.absences, priorite: 3) { $0.profil == .famille },
        DeclarationModule(.notes, priorite: 5) { famille($0) },
        // Saisie sur la grille d'évaluation `/eva/*` ; l'ancienne route `POST /eleves/{id}/notes` reste fermée (410, V0 D1).
        DeclarationModule(.saisieNotes, priorite: 8) { c in personnel(c) { $0.a("notes.saisir") } },
        DeclarationModule(.agenda, priorite: 7) { c in famille(c) || personnel(c) { $0.enseigne } },
        DeclarationModule(.edt, priorite: 6) { _ in true },
        DeclarationModule(.messagerie, priorite: 4) { _ in true },
        DeclarationModule(.formulaires) { famille($0) },
        DeclarationModule(.autorisations) { $0.profil == .famille },
        // Registre des violations (socle 27) : tout personnel déclare en trente secondes ; le registre reste sur le web.
        DeclarationModule(.signaler, priorite: 9) { c in personnel(c) { $0.a("violations.declarer") } },
        // Matériel (socle 44, M6) : tout le personnel signale une panne ; prêts, inventaire et suivi restent sur le web.
        DeclarationModule(.materiel, priorite: 10) { c in personnel(c) { $0.aEtablissement("agenda.lieux.lire") } },
        // Inclusion (IN10a) : aucun droit n'est émis pour l'AESH (le serveur juge sur l'affectation en cours) ; « Mes élèves »
        // est proposé au personnel qui n'a ni appel, ni vie scolaire, ni saisie de notes.
        DeclarationModule(.aesh) { c in
            personnel(c) { !$0.dejaVisibles.contains(.appel) && !$0.dejaVisibles.contains(.vieScolaire) && !$0.a("notes.saisir") }
        },
        DeclarationModule(.mesAmenagements) { famille($0) },
        // Inclusion (IN10b) : le serveur juge élève par élève (portée) ; l'ouverture d'un élève vaut accusé de lecture.
        DeclarationModule(.elevesAmenages) { c in personnel(c) { $0.a(InclusionIn10b.actionListeProfesseur) } },
        DeclarationModule(.mesConvocations) { famille($0) },
        // Fiche élève allégée (socle 2, E10) : l'annuaire des élèves, portée jugée par le serveur.
        DeclarationModule(.eleves) { c in personnel(c) { $0.a("eleves.annuaire") } },
        // Structure (socle 5) : « mes cours et mes groupes » en lecture ; aucune gestion de structure sur mobile (D-003).
        DeclarationModule(.mesClasses) { c in personnel(c) { $0.enseigne } },
        DeclarationModule(.profil) { _ in true },
    ]
}
