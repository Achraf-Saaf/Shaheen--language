  const [report, setReport] = useState<RunReport | null>(null);
  const [activePane, setActivePane] = useState<"program" | "compiler">("compiler");
  const [arena, setArena] = useState(true);
  const [compilerInfo, setCompilerInfo] = useState<CompilerStatus | null>(null);
  const [isBuilding, setIsBuilding] = useState(false);
