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
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MonContratRh
import fr.scolia.mobile.core.MonSolde
import fr.scolia.mobile.core.PaieCompteurs
import fr.scolia.mobile.core.paieMesContrats
import fr.scolia.mobile.core.paieMesSoldes

/** Déclaration de l'écran « Congés et contrat » (une ligne dans [RegistreEcrans]). */
val ecranPaieCompteurs = EcranDeclare(PaieCompteurs.MODULE) { m, _, _ -> EcranPaieCompteurs(m) }

// « Mes congés et mon contrat » (socle 49, RH-M1) : mes soldes de congés et de repos, mes contrats. Lecture seule ; le
// serveur ne rend que ce qui me concerne, aucune rémunération. Jamais gardé hors ligne (données de paie).

private fun <T> directPaie(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinonPaie(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

@Composable
fun EcranPaieCompteurs(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chargeur("paie-soldes", modele::sessionPerdue, { directPaie(ouvertSinonPaie(emptyList<MonSolde>()) { modele.client!!.paieMesSoldes() }) }) { l, _ ->
            Titre("Mes compteurs")
            if (l.isEmpty()) Text(PaieCompteurs.AUCUN_SOLDE)
            l.forEach { s -> Ligne(s.libelle, "", PaieCompteurs.solde(s)) }
            Text(PaieCompteurs.AIDE_CONGE, style = MaterialTheme.typography.bodySmall)
        }
        Chargeur("paie-contrats", modele::sessionPerdue, { directPaie(ouvertSinonPaie(emptyList<MonContratRh>()) { modele.client!!.paieMesContrats() }) }) { l, _ ->
            Titre("Mes contrats")
            val v = PaieCompteurs.visibles(l)
            if (v.isEmpty()) Text(PaieCompteurs.AUCUN_CONTRAT)
            v.forEach { c -> Ligne(PaieCompteurs.libelleType(c.typeContrat), PaieCompteurs.periode(c), PaieCompteurs.libelleEtat(c.etat)) }
        }
    }
}
