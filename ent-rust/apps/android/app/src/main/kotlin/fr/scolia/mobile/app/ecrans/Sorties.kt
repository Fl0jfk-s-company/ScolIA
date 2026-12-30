package fr.scolia.mobile.app.ecrans

import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_SORTIES
import fr.scolia.mobile.core.Sorties
import fr.scolia.mobile.core.detailSortieFamille
import fr.scolia.mobile.core.sortiesFamille

/**
 * Sorties et voyages (socle 42) : dates, destination, point de rendez-vous et situation de chaque enfant inscrit, puis
 * l'espace famille de la sortie (panier-repas, téléphone, documents : `VoyagesGestes.kt`). L'inscription et les paiements
 * se font sur le web. Rien en cache hors ligne.
 */
@Composable
fun EcranSorties(modele: AppModele) {
    val client = modele.client!!
    var ouverte by rememberSaveable { mutableStateOf<String?>(null) }
    val id = ouverte
    if (id != null) {
        DetailSortie(modele, id) { ouverte = null }
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Sorties et voyages")
        Chargeur("sorties-famille", modele::sessionPerdue, {
            Lecture(Sorties.ordonner(client.sortiesFamille()), false, System.currentTimeMillis())
        }) { sorties, _ ->
            if (sorties.isEmpty()) Text("Aucune sortie ni voyage à venir.", Modifier.testTag("sorties-vide"))
            sorties.forEach { s ->
                Ligne(
                    Sorties.titre(s), Sorties.detail(s),
                    modifier = Modifier.clickable(role = Role.Button) { ouverte = s.sortieId }.testTag("sortie-${s.sortieId}-${s.enfantPrenom}"),
                )
                Sorties.complements(s).forEach {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                HorizontalDivider()
            }
        }
        Text(Sorties.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Détail d'une sortie pour la famille : destination, dates, programme, coût, places, documents demandés. */
@Composable
private fun DetailSortie(modele: AppModele, id: String, retour: () -> Unit) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(retour, Modifier.testTag("sortie-retour")) { Text("Retour aux sorties") }
        Chargeur("sortie-detail-$id", modele::sessionPerdue, {
            Lecture(client.detailSortieFamille(id), false, System.currentTimeMillis())
        }) { d, _ ->
            Titre(d.titre)
            Sorties.lignesDetail(d).forEach { Text(it, Modifier.testTag("detail-ligne")) }
            if (d.etapes.isNotEmpty()) {
                Titre("Programme")
                d.etapes.forEach { Text(Sorties.ligneEtape(it)) }
            }
        }
        var espace by rememberSaveable(id) { mutableStateOf(false) }
        OutlinedButton({ espace = !espace }, Modifier.testTag("sortie-espace")) {
            Text(if (espace) "Masquer l'espace de la sortie" else "Informations, panier et documents")
        }
        if (espace) EspaceFamilleDeLaSortie(modele, id)
        Text(Sorties.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranSorties = EcranDeclare(MODULE_SORTIES) { m, _, _ -> EcranSorties(m) }
