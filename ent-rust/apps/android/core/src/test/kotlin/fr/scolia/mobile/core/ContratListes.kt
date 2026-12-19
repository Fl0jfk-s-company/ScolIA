package fr.scolia.mobile.core

import java.io.File

/**
 * Listes du contrat mobile lues par les bancs : le fichier historique `<nom>.txt` **et** tous les fichiers `.txt` du dossier `<nom>.d`
 * (un fichier par module, par ordre alphabétique). Un module neuf ajoute son fichier `routes.d/<module>.txt` (et
 * `cles_ignorees.d/<module>.txt`) sans toucher au fichier historique : plus de conflit entre PR mobiles parallèles.
 */
object ContratListes {
    fun lignes(dossier: File, nom: String): List<String> {
        val fichiers = listOf(File(dossier, "$nom.txt")) +
            File(dossier, "$nom.d").listFiles { f -> f.extension == "txt" }.orEmpty().sortedBy { it.name }
        return fichiers.filter { it.isFile }.flatMap { it.readLines() }.map { it.trim() }.filter { it.isNotEmpty() && !it.startsWith("#") }
    }
}
