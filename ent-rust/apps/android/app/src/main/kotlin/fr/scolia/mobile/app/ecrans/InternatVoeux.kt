package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InternatVoeux
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.VoeuxAnneeFamille
import fr.scolia.mobile.core.VoeuxFamille
import fr.scolia.mobile.core.anneesVoeuxFamille
import fr.scolia.mobile.core.saisirVoeuxFamille
import fr.scolia.mobile.core.voeuxFamille
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Internat : vœux de cohabitation » (une ligne dans [RegistreEcrans]). */
val ecranInternatVoeux = EcranDeclare(InternatVoeux.MODULE) { m, _, _ -> EcranInternatVoeux(m) }

// « Internat : vœux de cohabitation » (socle 41, famille) : jusqu'à trois camarades de classe, du préféré au moins souhaité.
// Le serveur ne propose que des camarades internes de la même classe et refuse tout autre choix. Rien en cache hors ligne.
// Les demandes de séparation et l'acceptation de chambre restent sur le web.

@Composable
fun EcranInternatVoeux(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Vœux de cohabitation")
        Text(InternatVoeux.EXPLICATION)
        Chargeur("internat-voeux-annees", modele::sessionPerdue, {
            Lecture(InternatVoeux.ordonner(modele.client!!.anneesVoeuxFamille()), false, System.currentTimeMillis())
        }) { l, _ ->
            if (l.isEmpty()) Text(InternatVoeux.AUCUNE_ANNEE, Modifier.testTag("voeux-vide"))
            l.forEach { VoeuxEnfant(modele, it) }
        }
        Text(InternatVoeux.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun VoeuxEnfant(modele: AppModele, a: VoeuxAnneeFamille) {
    Titre("${a.prenom} · ${InternatVoeux.libelleAnnee(a)}")
    Chargeur("internat-voeux-${a.eleveId}-${a.anneeId}", modele::sessionPerdue, {
        Lecture(modele.client!!.voeuxFamille(a.anneeId, a.eleveId), false, System.currentTimeMillis())
    }) { v, recharger -> Saisie(modele, a, v, recharger) }
    HorizontalDivider()
}

@Composable
private fun Saisie(modele: AppModele, a: VoeuxAnneeFamille, v: VoeuxFamille, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    var choix by remember(a.eleveId, a.anneeId, v) { mutableStateOf(InternatVoeux.choixInitiaux(v)) }
    var confirmer by remember(a.eleveId, a.anneeId) { mutableStateOf(false) }
    var envoi by remember(a.eleveId, a.anneeId) { mutableStateOf(false) }
    var message by remember(a.eleveId, a.anneeId) { mutableStateOf<String?>(null) }
    var erreur by remember(a.eleveId, a.anneeId) { mutableStateOf<String?>(null) }

    if (v.camarades.isEmpty()) {
        Text(InternatVoeux.AUCUN_CAMARADE, Modifier.testTag("voeux-aucun-camarade-${a.eleveId}"))
        return
    }

    Text(InternatVoeux.resume(v, choix), Modifier.testTag("voeux-resume-${a.eleveId}"))
    choix.forEachIndexed { i, id ->
        Text(InternatVoeux.ligneChoix(v, id, i + 1), style = MaterialTheme.typography.bodyLarge)
        if (i > 0) {
            OutlinedButton(
                enabled = !envoi, onClick = { choix = InternatVoeux.monter(choix, id) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("voeux-monter-${a.eleveId}-$id"),
            ) { Text("Passer au rang ${i}") }
        }
        OutlinedButton(
            enabled = !envoi, onClick = { choix = InternatVoeux.retirer(choix, id) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("voeux-retirer-${a.eleveId}-$id"),
        ) { Text("Retirer ${InternatVoeux.nomDe(v, id) ?: "ce camarade"}") }
    }
    InternatVoeux.proposables(v, choix).forEach { c ->
        OutlinedButton(
            enabled = !envoi, onClick = { choix = InternatVoeux.ajouter(choix, c.eleveId) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("voeux-ajouter-${a.eleveId}-${c.eleveId}"),
        ) { Text("Ajouter ${InternatVoeux.nom(c)}") }
    }
    MessageErreur(erreur)
    message?.let { Text(it) }
    Button(
        enabled = !envoi && InternatVoeux.modifie(v, choix), onClick = { confirmer = true },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("voeux-enregistrer-${a.eleveId}"),
    ) { Text("Enregistrer les vœux") }

    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Enregistrer les vœux ?") },
            text = { Text("${a.prenom} : ${InternatVoeux.resume(v, choix)} Ce sont des souhaits : l'internat décide de la répartition.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("voeux-confirmer"), onClick = {
                    envoi = true
                    erreur = null
                    message = null
                    portee.launch {
                        try {
                            val corps = InternatVoeux.corps(a, choix)
                            modele.cles.executer(InternatVoeux.intention(a, choix), famille = InternatVoeux.famille(a)) { k -> modele.client!!.saisirVoeuxFamille(corps, k) }
                            message = InternatVoeux.ENREGISTRE
                            recharger()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            erreur = e.message ?: "L'opération n'a pas abouti."
                        } finally {
                            envoi = false
                            confirmer = false
                        }
                    }
                }) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Retour") } },
        )
    }
}
