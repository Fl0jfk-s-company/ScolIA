package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ConsultationsDossier
import fr.scolia.mobile.core.DroitsDonnees
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.consultationsDossier

/** Déclaration de l'écran « Qui a consulté le dossier » (une ligne dans [RegistreEcrans]). */
val ecranConsultationsDossier = EcranDeclare(ConsultationsDossier.MODULE) { m, _, _ -> EcranConsultationsDossier(m) }

// Famille et élève (socle 27, §18.3) : qui (fonction et service), quand, quoi, par jour. Rien en cache hors ligne.

@Composable
fun EcranConsultationsDossier(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Qui a consulté le dossier")
        Text(ConsultationsDossier.MENTION, style = MaterialTheme.typography.bodySmall)
        Chargeur("consultations-dossier", modele::sessionPerdue, {
            Lecture(modele.client!!.consultationsDossier(), false, System.currentTimeMillis())
        }) { vue, _ ->
            if (vue.dossiers.isEmpty()) Text(ConsultationsDossier.AUCUN, Modifier.testTag("consultations-vide"))
            vue.dossiers.forEach { d ->
                Titre(ConsultationsDossier.titre(d))
                Text(ConsultationsDossier.synthese(d.total))
                d.jours.forEach { j ->
                    Text(DroitsDonnees.dateFr(j.jour), style = MaterialTheme.typography.titleSmall)
                    j.lignes.forEach { l ->
                        Card(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text("${ConsultationsDossier.heure(l.le)} · ${ConsultationsDossier.qui(l)}", style = MaterialTheme.typography.titleSmall)
                                Text(ConsultationsDossier.quoi(l), style = MaterialTheme.typography.bodySmall)
                            }
                        }
                    }
                }
            }
        }
    }
}
