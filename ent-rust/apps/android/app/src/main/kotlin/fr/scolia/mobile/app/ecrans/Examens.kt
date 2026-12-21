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
import fr.scolia.mobile.core.certificationsEleve
import fr.scolia.mobile.core.invitationsEleve
import fr.scolia.mobile.core.mesPassagesOraux
import fr.scolia.mobile.core.mesConvocationsExamens

/**
 * Examens de l'enfant (socle 38), en lecture seule : convocations (jour, heure, salle, table, matériel, aménagements),
 * certifications (Pix, ASSR, ASNS, PSC1) et cérémonie de remise. L'accord de publication, l'opposition au droit à l'image
 * et la réponse à l'invitation se font sur le web. Aucune lecture ne passe par le cache hors ligne (résultats, aménagements).
 */
@Composable
fun EcranExamens(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Examens")
        AvecEnfants(modele) { enfant ->
            Titre("Convocations")
            Chargeur("convocations-examens", modele::sessionPerdue, {
                Lecture(client.mesConvocationsExamens(), false, System.currentTimeMillis())
            }) { toutes, _ ->
                val l = Examens.convocationsDe(enfant.id, toutes)
                if (l.isEmpty()) Text("Aucune convocation pour ${enfant.prenom}.", Modifier.testTag("examens-convocations-vide"))
                l.forEach { c ->
                    Ligne(c.libelle, Examens.detailConvocation(c), modifier = Modifier.testTag("convocation-${c.libelle}"))
                    Examens.complementsConvocation(c).forEach {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    HorizontalDivider()
                }
            }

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
            Chargeur("certifications-${enfant.id}", modele::sessionPerdue, {
                Lecture(Examens.ordonnerPassages(client.certificationsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { passages, _ ->
                if (passages.isEmpty()) Text("Aucun passage de certification pour ${enfant.prenom}.", Modifier.testTag("examens-certifications-vide"))
                passages.forEach { p ->
                    Ligne(p.certification, Examens.detailPassage(p), droite = Examens.libelleResultat(p.resultat), modifier = Modifier.testTag("passage-${p.passageId}"))
                    HorizontalDivider()
                }
            }

            Titre("Cérémonie de remise")
            Chargeur("invitations-${enfant.id}", modele::sessionPerdue, {
                Lecture(Examens.ordonnerInvitations(client.invitationsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { invitations, _ ->
                if (invitations.isEmpty()) Text("Aucune cérémonie ouverte pour ${enfant.prenom}.", Modifier.testTag("examens-invitations-vide"))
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
}

/** Écran du module (registre). */
val ecranExamens = EcranDeclare(MODULE_EXAMENS) { m, _, _ -> EcranExamens(m) }
