package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EntretienOrientation
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Orientation
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.RencontreOrientation
import fr.scolia.mobile.core.entretiensOrientation
import fr.scolia.mobile.core.rencontresOrientation

// Orientation (socle 37), lecture seule : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire (3e, 2de) et
// les entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
// Aucune saisie ici : tout ce qui écrit reste sur le web (D-003). 403 et 404 sans oracle.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> sansOracle(vide: T, lire: suspend () -> T): T = try {
    lire()
} catch (e: ErreurApi.Interdit) {
    vide
} catch (e: ErreurApi.Introuvable) {
    vide
}

val ecranOrientation = EcranDeclare(Orientation.MODULE) { m, c, _ ->
    EcranOrientation(m, c.espace.profil, c.me.eleveId)
}

@Composable
fun EcranOrientation(modele: AppModele, profil: Profil, eleveId: String?) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Orientation")
        if (profil == Profil.FAMILLE) {
            AvecEnfants(modele) { enfant -> Suivi(modele, enfant.id) }
        } else if (eleveId != null) {
            Suivi(modele, eleveId)
        } else {
            Text("Aucun suivi d'orientation pour ce compte.")
        }
    }
}

@Composable
private fun Suivi(modele: AppModele, eleve: String) {
    val client = modele.client!!
    Text("Rencontre obligatoire", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-rencontres-$eleve", modele::sessionPerdue, { directe(sansOracle<List<RencontreOrientation>>(emptyList()) { client.rencontresOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucune rencontre prévue.")
        liste.forEach { r ->
            val quand = r.faiteLe ?: r.prevueLe
            Ligne(Orientation.libelleRencontre(r.etat), listOfNotNull(quand?.let { dateFr(it) }, r.motif?.takeIf { it.isNotBlank() }).joinToString(" — ").ifBlank { null })
        }
    }
    Text("Entretiens d'orientation", style = MaterialTheme.typography.titleSmall)
    Chargeur("orientation-entretiens-$eleve", modele::sessionPerdue, { directe(sansOracle<List<EntretienOrientation>>(emptyList()) { client.entretiensOrientation(eleve) }) }) { liste, _ ->
        if (liste.isEmpty()) Text("Aucun entretien.")
        liste.forEach { e ->
            val quand = e.tenuLe ?: e.prevuLe
            Ligne(e.motif, listOfNotNull(quand?.let { dateFr(it) }, e.lieu?.takeIf { it.isNotBlank() }, Orientation.suitesVisibles(e)?.let { "Suites : $it" }).joinToString(" — ").ifBlank { null }, droite = Orientation.libelleEntretien(e.etat))
        }
    }
}
