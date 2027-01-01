package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Pilotage
import fr.scolia.mobile.core.TableauPilotage
import fr.scolia.mobile.core.TuilePilotage
import fr.scolia.mobile.core.alertesPilotage
import fr.scolia.mobile.core.comparaisonPilotage
import fr.scolia.mobile.core.periodesPilotage
import fr.scolia.mobile.core.profilsPilotage
import fr.scolia.mobile.core.tableauPilotage
import java.time.LocalDate

/** Déclaration de l'écran « Pilotage » (une ligne dans [RegistreEcrans]). */
val ecranPilotage = EcranDeclare(Pilotage.MODULE) { m, _, _ -> EcranPilotage(m) }

// « Pilotage » (socle 47), lecture seule : période, profil, tuiles et valeurs, comparaison à l'an dernier. Le serveur masque :
// une cellule masquée n'a aucun nombre dans la réponse, l'appli affiche « — » et la raison. Rien en cache hors ligne.

/** Période existante du jour pour la nature choisie (lecture seule : aucune période n'est créée), puis tableau du profil. */
private suspend fun chargerTableau(modele: AppModele, nature: String, profil: String, jour: String): Pair<TableauPilotage?, String?> {
    val client = modele.client!!
    val periode = Pilotage.periodeDuJour(client.periodesPilotage(nature), nature, jour) ?: return null to Pilotage.AUCUNE_PERIODE
    return client.tableauPilotage(profil, periode.id) to null
}

@Composable
fun EcranPilotage(modele: AppModele) {
    var nature by rememberSaveable { mutableStateOf("mois") }
    var profil by rememberSaveable { mutableStateOf("direction") }
    val jour = remember { LocalDate.now().toString() }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Pilotage")
        Text(Pilotage.MENTION, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Pilotage.NATURES.forEach { (code, libelle) ->
            FilterChip(
                selected = nature == code, onClick = { nature = code }, label = { Text(libelle) },
                modifier = Modifier.heightIn(min = 48.dp).testTag("pilotage-nature-$code"),
            )
        }
        Chargeur("pilotage-profils", modele::sessionPerdue, {
            Lecture(Pilotage.profilsProposes(modele.client!!.profilsPilotage()), false, System.currentTimeMillis())
        }) { proposes, _ ->
            val affiche = Pilotage.profilAffiche(profil, proposes)
            proposes.forEach { (code, libelle) ->
                FilterChip(
                    selected = affiche == code, onClick = { profil = code }, label = { Text(libelle) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("pilotage-profil-$code"),
                )
            }
            if (affiche == null) {
                Text(Pilotage.AUCUN_PROFIL, Modifier.testTag("pilotage-aucun-profil"))
            } else {
                TableauVue(modele, nature, affiche, jour)
            }
        }
    }
}

@Composable
private fun TableauVue(modele: AppModele, nature: String, profil: String, jour: String) {
    Chargeur("pilotage-$nature-$profil-$jour", modele::sessionPerdue, {
        Lecture(chargerTableau(modele, nature, profil, jour), false, System.currentTimeMillis())
    }) { (tableau, refus), _ ->
        when {
            refus != null -> Text(refus, Modifier.testTag("pilotage-refus"))
            tableau == null || tableau.tuiles.isEmpty() -> Text(Pilotage.TABLEAU_VIDE, Modifier.testTag("pilotage-vide"))
            else -> {
                AlertesVue(modele, tableau)
                Pilotage.trier(tableau.tuiles).forEach { TuileVue(modele, it, tableau.periodeId) }
            }
        }
    }
}

/** Alertes non closes de la période, avant les tuiles : ce qui demande une action. */
@Composable
private fun AlertesVue(modele: AppModele, tableau: TableauPilotage) {
    Chargeur("pilotage-alertes-${tableau.periodeId}", modele::sessionPerdue, {
        Lecture(modele.client!!.alertesPilotage(tableau.periodeId), false, System.currentTimeMillis())
    }) { alertes, _ ->
        alertes.filter { it.etat != "close" }.forEach { a ->
            val libelle = tableau.tuiles.firstOrNull { it.code == a.indicateurCode }?.libelle
            Text(Pilotage.ligneAlerte(a, libelle), Modifier.testTag("pilotage-alerte"), color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun TuileVue(modele: AppModele, t: TuilePilotage, periode: String) {
    var comparer by remember(t.code, periode) { mutableStateOf(false) }
    Titre(t.libelle)
    t.mention?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
    val valeurs = t.valeurs
    if (valeurs == null) {
        Text(Pilotage.NON_DISPONIBLE, Modifier.testTag("pilotage-indisponible-${t.code}"))
    } else {
        valeurs.forEach { Text(Pilotage.ligne(it), Modifier.testTag("pilotage-valeur-${t.code}")) }
        valeurs.firstOrNull()?.let { v -> Pilotage.calculeLe(v).takeIf { it.isNotEmpty() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) } }
        OutlinedButton(
            onClick = { comparer = !comparer },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("pilotage-comparer-${t.code}"),
        ) { Text(if (comparer) "Masquer la comparaison" else "Comparer à l'an dernier") }
        if (comparer) {
            Chargeur("pilotage-comparaison-${t.code}-$periode", modele::sessionPerdue, {
                Lecture(modele.client!!.comparaisonPilotage(t.code, periode), false, System.currentTimeMillis())
            }) { c, _ -> Pilotage.lignesComparaison(c).forEach { Text(it) } }
        }
    }
    HorizontalDivider()
}
