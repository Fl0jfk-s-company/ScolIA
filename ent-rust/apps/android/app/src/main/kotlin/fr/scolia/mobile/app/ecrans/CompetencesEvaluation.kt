package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.CompetencesEvaluation
import fr.scolia.mobile.core.GrilleCompetences
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.ReferentielNational
import fr.scolia.mobile.core.SaisirColonnesBody
import fr.scolia.mobile.core.competencesEvaluation
import fr.scolia.mobile.core.competencesNational
import fr.scolia.mobile.core.saisirCompetencesEvaluation
import kotlinx.coroutines.launch

@Composable
fun EcranCompetencesEvaluation(modele: AppModele, evaluationId: String, retour: () -> Unit) {
    androidx.activity.compose.BackHandler(onBack = retour) // pendant le chargement ; ensuite, celui de la saisie
    Chargeur("competences-evaluation-$evaluationId", modele::sessionPerdue, {
        val c = modele.client!!
        Lecture(c.competencesEvaluation(evaluationId) to c.competencesNational(), false, System.currentTimeMillis())
    }) { (g, national), _ -> SaisieCompetences(modele, evaluationId, g, national, retour) }
}

@Composable
private fun SaisieCompetences(modele: AppModele, evaluationId: String, initiale: GrilleCompetences, national: ReferentielNational, retour: () -> Unit) {
    var grille by remember { mutableStateOf(initiale) }
    val saisi = remember { mutableStateMapOf<String, String>() }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var occupe by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val saisies = CompetencesEvaluation.modifications(grille, saisi)
    var quitter by remember { mutableStateOf(false) }
    val partir: () -> Unit = {
        if (!occupe) {
            if (saisies.isEmpty()) retour() else { quitter = true }
        }
    }
    androidx.activity.compose.BackHandler(onBack = partir)
    if (quitter) {
        AlertDialog(
            onDismissRequest = { quitter = false },
            title = { Text("Quitter sans enregistrer ?") },
            text = { Text("${saisies.size} case(s) modifiée(s) seront perdues.") },
            confirmButton = { TextButton(onClick = retour) { Text("Quitter") } },
            dismissButton = { TextButton(onClick = { quitter = false }) { Text("Rester") } },
        )
    }

    LazyColumn(Modifier.fillMaxWidth()) {
        item {
            Titre(grille.titre)
            OutlinedButton(onClick = partir, enabled = !occupe, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour") }
            if (grille.elements.isEmpty()) Text("Aucune compétence sur cette évaluation : choisissez-les depuis le web.")
            if (grille.peutSaisir && grille.elements.isNotEmpty()) {
                Button(
                    enabled = saisies.isNotEmpty() && !occupe,
                    modifier = Modifier.heightIn(min = 48.dp),
                    onClick = {
                        occupe = true
                        erreur = null
                        portee.launch {
                            try {
                                grille = modele.client!!.saisirCompetencesEvaluation(evaluationId, SaisirColonnesBody(saisies))
                                saisi.clear()
                                info = "${saisies.size} case(s) enregistrée(s)."
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message ?: "Envoi impossible."
                            } finally {
                                occupe = false
                            }
                        }
                    },
                ) { Text(if (saisies.isEmpty()) "Enregistrer" else "Enregistrer (${saisies.size})") }
            }
            MessageErreur(erreur)
            info?.let { Text(it) }
        }
        items(grille.eleves, key = { it.eleveId }) { l ->
            Text("${l.nom} ${l.prenom}")
            val empeche = l.empeche
            if (empeche != null) {
                Text(CompetencesEvaluation.libelleEmpeche(empeche))
            } else {
                l.cases.forEach { c ->
                    val cle = "${l.eleveId}|${c.elementId}"
                    val element = grille.elements.firstOrNull { it.id == c.elementId }
                    val options = CompetencesEvaluation.options(national.echelles.firstOrNull { it.code == c.echelleCode }, CompetencesEvaluation.valeur(c))
                    val valeur = saisi[cle] ?: CompetencesEvaluation.valeur(c)
                    var ouvert by remember(cle) { mutableStateOf(false) }
                    Text("${element?.code ?: ""} ${element?.libelle ?: ""}")
                    Box {
                        OutlinedButton(
                            enabled = grille.peutSaisir && l.saisieOuverte && !occupe,
                            onClick = { ouvert = true },
                            modifier = Modifier.heightIn(min = 48.dp),
                        ) { Text(options.firstOrNull { it.first == valeur }?.second ?: "—") }
                        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
                            options.forEach { (v, libelle) ->
                                DropdownMenuItem(text = { Text(libelle) }, onClick = { saisi[cle] = v; ouvert = false })
                            }
                        }
                    }
                }
            }
            HorizontalDivider()
        }
    }
}
