package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Examens
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_EXAMENS
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.certificationsEleve
import fr.scolia.mobile.core.invitationsEleve
import fr.scolia.mobile.core.mesPassagesOraux
import fr.scolia.mobile.core.mesConvocationsExamens
import fr.scolia.mobile.core.mesEpreuvesExamens
import fr.scolia.mobile.core.mesInscriptionsExamens
import fr.scolia.mobile.core.mesResultatsExamens

/**
 * Examens (socle 38), en lecture seule : convocations (jour, heure, salle, table, matériel, aménagements), résultats publiés (EX13),
 * certifications (Pix, ASSR, ASNS, PSC1) et cérémonie de remise. L'accord de publication, l'opposition au droit à l'image
 * et la réponse à l'invitation se font sur le web. Aucune lecture ne passe par le cache hors ligne (résultats, aménagements).
 */
@Composable
fun EcranExamens(modele: AppModele, profil: Profil, eleveId: String?) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Examens")
        if (profil == Profil.ELEVE) {
            // L'élève ne voit que ses propres convocations et résultats ; le serveur filtre déjà sur son compte.
            if (eleveId == null) Text("Votre compte n'est pas rattaché à un élève.") else {
                SectionsExamens(modele, eleveId, "vous", famille = false)
            }
        } else {
            AvecEnfants(modele) { enfant -> SectionsExamens(modele, enfant.id, enfant.prenom, famille = true) }
        }
    }
}

@Composable
private fun SectionsExamens(modele: AppModele, eleveId: String, prenom: String, famille: Boolean) {
    val client = modele.client!!
    Titre("Calendrier des épreuves")
    Chargeur("calendrier-examens", modele::sessionPerdue, {
        Lecture(client.mesEpreuvesExamens(), false, System.currentTimeMillis())
    }) { toutes, _ ->
        val l = Examens.calendrierDe(eleveId, toutes)
        if (l.isEmpty()) Text("Aucun calendrier publié pour $prenom.", Modifier.testTag("examens-calendrier-vide"))
        l.forEach { e ->
            Ligne(e.libelle, Examens.detailEpreuve(e), modifier = Modifier.testTag("epreuve-${e.libelle}"))
            HorizontalDivider()
        }
    }

    Titre("Convocations")
    Chargeur("convocations-examens", modele::sessionPerdue, {
        Lecture(client.mesConvocationsExamens(), false, System.currentTimeMillis())
    }) { toutes, _ ->
        val l = Examens.convocationsDe(eleveId, toutes)
        if (l.isEmpty()) Text("Aucune convocation pour $prenom.", Modifier.testTag("examens-convocations-vide"))
        l.forEach { c ->
            Ligne(c.libelle, Examens.detailConvocation(c), modifier = Modifier.testTag("convocation-${c.libelle}"))
            Examens.complementsConvocation(c).forEach {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            HorizontalDivider()
        }
    }

    Titre("Inscriptions")
    Chargeur("inscriptions-examens", modele::sessionPerdue, {
        Lecture(client.mesInscriptionsExamens(), false, System.currentTimeMillis())
    }) { toutes, _ ->
        val l = Examens.inscriptionsDe(eleveId, toutes)
        if (l.isEmpty()) Text("Aucune inscription pour $prenom.", Modifier.testTag("examens-inscriptions-vide"))
        l.forEach { i ->
            Ligne(Examens.libelleExamen(i.examen), Examens.etatInscription(i), modifier = Modifier.testTag("inscription-${i.inscriptionId}"))
            HorizontalDivider()
        }
    }

    Titre("Résultats")
    Chargeur("resultats-examens", modele::sessionPerdue, {
        Lecture(client.mesResultatsExamens(), false, System.currentTimeMillis())
    }) { tous, _ ->
        val l = Examens.resultatsDe(eleveId, tous)
        if (l.isEmpty()) Text("Aucun résultat publié pour $prenom.", Modifier.testTag("examens-resultats-vide"))
        l.forEach { r ->
            Ligne(Examens.titreResultat(r), Examens.detailResultat(r), droite = Examens.libelleDecision(r.decision), modifier = Modifier.testTag("resultat-${r.examenCode}-${r.sessionLibelle}"))
            HorizontalDivider()
        }
    }

    if (famille) {
        Titre("Oraux")
        Chargeur("oraux-examens", modele::sessionPerdue, {
            Lecture(Examens.ordonnerPassagesOraux(client.mesPassagesOraux()), false, System.currentTimeMillis())
        }) { passages, _ ->
            if (passages.isEmpty()) Text("Aucun passage d'oral prévu.", Modifier.testTag("examens-oraux-vide"))
            passages.forEach { p ->
                Ligne("Passage d'oral", Examens.detailPassageOral(p), droite = Examens.libelleEtatPassageOral(p.etat), modifier = Modifier.testTag("oral-${p.candidatId}-${p.debut}"))
                HorizontalDivider()
            }
            if (passages.isNotEmpty()) Text(Examens.MENTION_ORAUX, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }

        Titre("Certifications")
        Chargeur("certifications-$eleveId", modele::sessionPerdue, {
            Lecture(Examens.ordonnerPassages(client.certificationsEleve(eleveId)), false, System.currentTimeMillis())
        }) { passages, _ ->
            if (passages.isEmpty()) Text("Aucun passage de certification pour $prenom.", Modifier.testTag("examens-certifications-vide"))
            passages.forEach { p ->
                Ligne(p.certification, Examens.detailPassage(p), droite = Examens.libelleResultat(p.resultat), modifier = Modifier.testTag("passage-${p.passageId}"))
                HorizontalDivider()
            }
        }

        Titre("Cérémonie de remise")
        Chargeur("invitations-$eleveId", modele::sessionPerdue, {
            Lecture(Examens.ordonnerInvitations(client.invitationsEleve(eleveId)), false, System.currentTimeMillis())
        }) { invitations, _ ->
            if (invitations.isEmpty()) Text("Aucune cérémonie ouverte pour $prenom.", Modifier.testTag("examens-invitations-vide"))
            invitations.forEach { i ->
                Ligne(i.titre, Examens.detailInvitation(i), modifier = Modifier.testTag("invitation-${i.ceremonieId}"))
                Examens.decisionsInvitation(i).forEach {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        Text(Examens.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranExamens = EcranDeclare(MODULE_EXAMENS) { m, c, _ -> EcranExamens(m, c.espace.profil, c.me.eleveId) }
