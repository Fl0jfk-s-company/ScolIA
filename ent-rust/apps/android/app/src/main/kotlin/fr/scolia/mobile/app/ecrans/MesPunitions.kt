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

// Socle 13 : mes punitions et, pour la vie scolaire, celles à suivre.

val ecranMesPunitions = EcranDeclare(MesPunitions.MODULE) { m, c, _ -> EcranMesPunitions(m, c.espace.suitRetenues) }

@Composable
fun EcranMesPunitions(modele: AppModele, suivi: Boolean) {
    var version by remember { mutableStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var aConfirmer by remember { mutableStateOf<Pair<String, String>?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes punitions")
        MessageErreur(erreur)
        if (suivi) Chargeur("punitions-suivre-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.punitionsASuivre(), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isNotEmpty()) Text("Retenues à suivre", style = MaterialTheme.typography.titleMedium)
            liste.forEach { p ->
                Text("${p.eleveNom} · ${MesPunitions.libelleEtat(p.etat)} · donnée le ${Sorties.dateHeure(p.donneeLe)}")
                TextButton(onClick = { aConfirmer = p.punitionId to p.eleveNom }, modifier = Modifier.heightIn(min = 48.dp).testTag("punition-faite-${p.punitionId}")) { Text("Marquer faite") }
                HorizontalDivider()
            }
        }
        Chargeur("punitions-miennes-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.mesPunitions(), false, System.currentTimeMillis())
        }) { liste, _ ->
            Text("Données par moi", style = MaterialTheme.typography.titleMedium)
            if (liste.isEmpty()) Text("Aucune punition donnée.")
            MesPunitions.trier(liste).forEach { p ->
                Text("${p.eleveNom} · ${p.typeLibelle}", style = MaterialTheme.typography.titleSmall)
                Text(listOfNotNull(MesPunitions.libelleEtat(p.etat), p.echeance?.let { "pour le ${Sorties.date(it)}" }, p.seanceLieu).joinToString(" · "))
                p.motifFamille?.let { Text(it) }
                p.travail?.let { Text("Travail : $it") }
                if (MesPunitions.peutMarquerFaite(p.etat)) {
                    TextButton(onClick = { aConfirmer = p.id to p.eleveNom }, modifier = Modifier.heightIn(min = 48.dp).testTag("punition-faite-${p.id}")) { Text("Marquer faite") }
                }
                HorizontalDivider()
            }
        }
    }
    aConfirmer?.let { (id, nom) ->
        Confirmation("Punition faite ?", nom, "Marquer faite", "punition-confirmer", { aConfirmer = null }) {
            aConfirmer = null
            portee.launch {
                erreur = executerGeste(modele, MesPunitions.MESSAGE_COUPURE) {
                    modele.cles.executer("punition-faite:$id") { k -> modele.client!!.marquerPunitionFaite(id, k) }
                }
                version++
            }
        }
    }
}
