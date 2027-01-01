package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ficheEleve
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.syntheseEleve

// Fiche élève allégée (socle 2, E10) : recherche puis fiche (désignation, classe, pastilles autorisées). Jamais l'état civil
// ni les identifiants (l'appli ne les décode pas), jamais le cache hors ligne ; le serveur juge (portée, protégés = 404).

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
fun EcranEleves(modele: AppModele) {
    var ouvert by remember { mutableStateOf<EleveLigne?>(null) }
    val actuel = ouvert
    if (actuel != null) {
        FicheAllegee(modele, actuel) { ouvert = null }
        return
    }
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var decalage by remember { mutableLongStateOf(0L) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Élèves")
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Nom ou prénom") },
            singleLine = true,
            isError = !FicheEleve.termeRecevable(saisie),
            supportingText = { if (!FicheEleve.termeRecevable(saisie)) Text("Au moins deux caractères.") },
            modifier = Modifier.fillMaxWidth().testTag("eleves-recherche"),
        )
        Button(
            onClick = { if (FicheEleve.termeRecevable(saisie)) { terme = saisie.trim(); decalage = 0 } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("eleves-chercher"),
        ) { Text("Rechercher") }
        Chargeur("eleves|$terme|$decalage", modele::sessionPerdue, {
            directe(
                try {
                    client.listerEleves(terme, decalage)
                } catch (e: ErreurApi.Interdit) {
                    EleveListe()
                },
            )
        }) { l, _ ->
            Text(FicheEleve.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.eleves.forEach { e ->
                Ligne(FicheEleve.nomComplet(e), listOfNotNull(e.classe, FicheEleve.libelleStatut(e.statut).takeIf { e.statut != "actif" }).joinToString(" — ").ifBlank { null })
                OutlinedButton(onClick = { ouvert = e }, modifier = Modifier.heightIn(min = 48.dp).testTag("eleve-${e.id}")) { Text("Ouvrir la fiche") }
                HorizontalDivider()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (l.decalage > 0) OutlinedButton(onClick = { decalage = maxOf(0L, decalage - FicheEleve.PAGE) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Précédents") }
                if (FicheEleve.encore(l)) OutlinedButton(onClick = { decalage += FicheEleve.PAGE }, modifier = Modifier.heightIn(min = 48.dp).testTag("eleves-suivants")) { Text("Suivants") }
            }
        }
    }
}

@Composable
private fun FicheAllegee(modele: AppModele, ligne: EleveLigne, fermer: () -> Unit) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre(FicheEleve.nomComplet(ligne))
        Chargeur("fiche-${ligne.id}", modele::sessionPerdue, {
            // 403 et 404 (hors portée, élève protégé) : même message, sans dire si l'élève existe.
            directe(
                try {
                    client.ficheEleve(ligne.id)
                } catch (e: ErreurApi.Interdit) {
                    null
                } catch (e: ErreurApi.Introuvable) {
                    null
                },
            )
        }) { f, _ ->
            if (f == null) {
                Text("Information non disponible.")
            } else {
                Ligne("Classe", f.classe ?: "Non renseignée")
                Ligne("Situation", FicheEleve.libelleStatut(f.status))
                f.regime?.let { Ligne("Régime", it) }
                f.site?.let { Ligne("Site", it) }
            }
        }
        Titre("Points d'attention")
        Chargeur("synthese-${ligne.id}", modele::sessionPerdue, {
            directe(
                try {
                    client.syntheseEleve(ligne.id).pastilles
                } catch (e: ErreurApi.Interdit) {
                    emptyList()
                } catch (e: ErreurApi.Introuvable) {
                    emptyList()
                },
            )
        }) { pastilles, _ ->
            if (pastilles.isEmpty()) Text("Rien à signaler.")
            FicheEleve.ordonnees(pastilles).forEach { p ->
                Ligne(p.libelle, listOfNotNull(FicheEleve.echeance(p, ::dateFr), p.valeurCode).joinToString(" — ").ifBlank { null }, droite = FicheEleve.libelleGravite(p.gravite))
            }
        }
        FaitsAccueilDeLEleve(modele, ligne.id)
        AppelerFamille(modele, ligne.id)
        OutlinedButton(onClick = fermer, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour") }
    }
}
