package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

// Socle 8 : familles à prévenir autrement et SMS reçus, pour la vie scolaire. Rien n'est gardé sur le téléphone.

val ecranFamillesAPrevenir = EcranDeclare(FamillesAPrevenir.MODULE) { m, _, _ -> EcranFamillesAPrevenir(m) }

@Composable
fun EcranFamillesAPrevenir(modele: AppModele) {
    var version by remember { mutableStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(intention: String, geste: suspend (String) -> Unit) {
        portee.launch {
            erreur = executerGeste(modele, FamillesAPrevenir.MESSAGE_COUPURE) { modele.cles.executer(intention) { k -> geste(k) } }
            version++
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Familles à prévenir")
        MessageErreur(erreur)
        Chargeur("avis-bilan-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.bilanAvis(), false, System.currentTimeMillis())
        }) { b, _ -> Text(FamillesAPrevenir.resume(b)) }
        Text("À prévenir autrement", style = MaterialTheme.typography.titleMedium)
        Chargeur("avis-a-prevenir-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.famillesAPrevenir(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Personne à appeler.")
            liste.forEach { f ->
                Text(f.destinataire, style = MaterialTheme.typography.titleSmall)
                Text(listOfNotNull(f.eleve, f.libelle, "avant le ${Sorties.dateHeure(f.echeance)}", if (f.enRetard) "en retard" else null).joinToString(" · "))
                FamillesAPrevenir.RESULTATS.forEach { (code, libelle) ->
                    OutlinedButton(
                        onClick = { agir("appel-famille:${f.id}:$code") { k -> modele.client!!.noterResultatAppel(f.id, code, k) } },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("famille-${f.id}-$code"),
                    ) { Text(libelle) }
                }
                HorizontalDivider()
            }
        }
        Text("SMS reçus", style = MaterialTheme.typography.titleMedium)
        Chargeur("avis-sms-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.smsRecus(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun SMS reçu.")
            liste.forEach { s ->
                Text("${s.personne ?: s.expediteur} · ${Sorties.dateHeure(s.recuLe)}", style = MaterialTheme.typography.titleSmall)
                Text(s.texte)
                if (s.traite) Text("Traité") else TextButton(
                    onClick = { agir("sms-traite:${s.id}") { k -> modele.client!!.traiterSms(s.id, k) } },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("sms-${s.id}"),
                ) { Text("Marquer traité") }
                HorizontalDivider()
            }
        }
    }
}
