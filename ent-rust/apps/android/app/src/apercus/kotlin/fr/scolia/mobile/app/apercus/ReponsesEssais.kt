package fr.scolia.mobile.app.apercus

/** Réponses fictives des écrans récents qui n'ont pas de fixture de contrat, pour les captures d'essai seulement. */
object ReponsesEssais {
    private fun eleve(i: Int, prenom: String, nom: String) = """{"id":"e$i","nom":"$nom","prenom":"$prenom"}"""

    private val plan = """{"cours_id":"c1","libelle":"Mathématiques","cible":"4B","rangees":4,"colonnes":5,"version":1,"modifiable":true,
        "places":[{"rang":1,"colonne":1,"eleve_id":"e1"},{"rang":1,"colonne":2,"eleve_id":"e2"},{"rang":1,"colonne":3,"eleve_id":"e3"},
        {"rang":2,"colonne":1,"eleve_id":"e4"}],
        "eleves":[${listOf(eleve(1, "Ginny", "Weasley"), eleve(2, "Jean-Baptiste", "de La Rochefoucauld"), eleve(3, "Léo", "Durand"),
        eleve(4, "Anne-Charlotte", "Lefebvre-Dubois"), eleve(5, "Zoé", "Martin"), eleve(6, "Mohamed", "Benali")).joinToString(",")}]}"""

    private val agenda = """[{"travail":{"id":"t1","matiere_libelle":"Mathématiques","auteur":"M. Durand","type_travail":"a_faire",
        "titre":"Exercices sur les fractions","consigne":"Faire l'exercice en ligne.","pour_le":"2027-03-10","exercices_travail_id":"tr1"},"fait":false}]"""

    val toutes: Map<String, String> = mapOf(
        "GET /cahier/c2/cours" to """[{"cours_id":"c1","libelle":"Mathématiques","cible":"4B"}]""",
        "GET /cahier/plan-classe/cours/{id}" to plan,
        "GET /cahier/agenda" to agenda,
        "GET /cahier/c10/travaux/{id}/passation" to """[{"exercice_id":"x1","titre":"Les fractions","consigne":"Coche la bonne réponse.",
            "nb_questions":2,"bareme":4.0,"tentatives_max":3,"tentatives_faites":0,"duree_accordee_min":15,"peut_commencer":true}]""",
        "POST /cahier/c10/travaux/{id}/exercices/{x}/tentatives" to """{"id":"te1","titre":"Les fractions","consigne":"Coche la bonne réponse.",
            "numero":1,"secondes_restantes":900,"bareme":4.0,"questions":[{"id":"q1","rang":1,"type":"choix_unique","enonce":"Combien font 1/2 + 1/4 ?",
            "points":2.0,"choix":[{"id":"a","libelle":"3/4"},{"id":"b","libelle":"2/6"},{"id":"c","libelle":"1/3"}]}]}""",
        "GET /ia/plans" to """[{"id":"p1","termine":false,"etapes":[{"rang":1,"commande_code":"message.envoyer_brouillon","etat":"executee"},
            {"rang":2,"commande_code":"message.envoyer_brouillon","etat":"prevue"}]}]""",
        "GET /stages/mes-conventions" to """[{"stage_id":"s1","eleve":"Ginny Weasley","organisme":"Boulangerie du Centre","du":"2027-03-01",
            "au":"2027-03-12","etat":"signee","a_signer":false,"message_urgence":"Vie scolaire : 01 02 03 04 05"}]""",
        "GET /stages/mes-allocations" to """{"periodes":[]}""",
        "GET /stages/offres" to "[]",
        "GET /stages/candidatures" to "[]",
        "GET /stages/avenants" to """[{"id":"av1","stage_id":"s1","eleve":"Ginny Weasley","organisme":"Boulangerie du Centre",
            "nouveau_du":"2027-03-08","nouveau_au":"2027-03-19","motif":"Fermeture de l'entreprise la première semaine","etat":"demande"}]""",
    )
}
